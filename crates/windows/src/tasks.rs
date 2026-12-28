//! Our two scheduled tasks: the tray of the desktop user, and the proxy of older versions.
//! Every change first checks that the task is ours. A foreign one with the same name stays.

use std::io;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, RPC_E_CHANGED_MODE, VARIANT_BOOL};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::TaskScheduler::{
    IExecAction, IRegisteredTask, ITaskFolder, ITaskService, TASK_CREATE_OR_UPDATE,
    TASK_LOGON_INTERACTIVE_TOKEN, TASK_STATE_QUEUED, TASK_STATE_RUNNING, TaskScheduler,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{BSTR, Interface};

/// A task as it is registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub xml: String,
    pub running: bool,
    /// The program and arguments of its only action. Empty for anything else.
    pub program: String,
    pub arguments: String,
}

impl Task {
    fn runs(&self, program: &Path) -> bool {
        let own = self.program.trim_matches('"').to_lowercase();
        own == program.to_string_lossy().to_lowercase()
    }

    /// Whether this starts the tray of the installed program.
    pub fn is_tray(&self, service_exe: &Path) -> bool {
        self.runs(service_exe) && self.arguments.trim() == "--tray"
    }

    /// Whether this starts the proxy of a version before the Windows service. Those ran as a
    /// PowerShell script from the folder the user had unpacked, so the folder proves nothing.
    pub fn is_legacy_proxy(&self, system_root: &Path) -> bool {
        let shell = system_root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        self.runs(&shell) && runs_legacy_script(&self.arguments)
    }
}

/// Whether PowerShell is told to run the old proxy script. A command that only mentions the
/// script, to read or edit it, does not count.
pub(crate) fn runs_legacy_script(arguments: &str) -> bool {
    let arguments = arguments.to_lowercase();
    let Some((_, rest)) = arguments.split_once("-file ") else {
        return false;
    };
    let rest = rest.trim_start();
    let script = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next(),
        None => rest.split_whitespace().next(),
    };
    script.is_some_and(|script| script.rsplit('\\').next() == Some("vasleshkon-proxy.ps1"))
}

struct Com;

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: balances the successful initialization in `connect`.
        unsafe { CoUninitialize() };
    }
}

/// The root folder of the Task Scheduler. Stays on the thread that connected.
pub struct Tasks {
    folder: ITaskFolder,
    // Released after the folder.
    _com: Option<Com>,
}

impl Tasks {
    pub fn connect() -> io::Result<Self> {
        // SAFETY: this thread may already use COM in another mode, which works as well. Then
        // there is nothing to balance.
        let com = match unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) } {
            RPC_E_CHANGED_MODE => None,
            result => {
                result.ok()?;
                Some(Com)
            }
        };
        // SAFETY: COM is initialized on this thread. Empty variants mean this computer and the
        // current user.
        let folder = unsafe {
            let service: ITaskService =
                CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let none = VARIANT::default();
            service.Connect(&none, &none, &none, &none)?;
            service.GetFolder(&BSTR::from("\\"))?
        };
        Ok(Self { folder, _com: com })
    }

    fn get(&self, name: &str) -> io::Result<Option<IRegisteredTask>> {
        // SAFETY: the folder is a live interface and the name a valid string.
        match unsafe { self.folder.GetTask(&BSTR::from(name)) } {
            Ok(task) => Ok(Some(task)),
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn find(&self, name: &str) -> io::Result<Option<Task>> {
        let Some(task) = self.get(name)? else {
            return Ok(None);
        };
        // SAFETY: all calls go to live interfaces and write to valid places.
        unsafe {
            let state = task.State()?;
            let actions = task.Definition()?.Actions()?;
            let (mut program, mut arguments) = (BSTR::new(), BSTR::new());
            let mut count = 0;
            actions.Count(&mut count)?;
            if count == 1
                && let Ok(action) = actions.get_Item(1)?.cast::<IExecAction>()
            {
                action.Path(&mut program)?;
                action.Arguments(&mut arguments)?;
            }
            Ok(Some(Task {
                xml: String::from_utf16_lossy(&task.Xml()?),
                running: [TASK_STATE_RUNNING, TASK_STATE_QUEUED].contains(&state),
                program: String::from_utf16_lossy(&program),
                arguments: String::from_utf16_lossy(&arguments),
            }))
        }
    }

    /// Creates or replaces a task. Also puts one back exactly as `find` described it.
    pub fn register(&self, name: &str, xml: &str) -> io::Result<()> {
        let none = VARIANT::default();
        // SAFETY: the folder is a live interface. The user and the rights come from the text.
        unsafe {
            self.folder.RegisterTask(
                &BSTR::from(name),
                &BSTR::from(xml),
                TASK_CREATE_OR_UPDATE.0,
                &none,
                &none,
                TASK_LOGON_INTERACTIVE_TOKEN,
                &none,
            )?;
        }
        Ok(())
    }

    pub fn start(&self, name: &str) -> io::Result<()> {
        let task = self.get(name)?.ok_or(io::ErrorKind::NotFound)?;
        // SAFETY: a live interface and an empty parameter.
        unsafe { task.Run(&VARIANT::default())? };
        Ok(())
    }

    /// Ends the running instances. A missing task has none.
    pub fn stop(&self, name: &str) -> io::Result<()> {
        if let Some(task) = self.get(name)? {
            // SAFETY: a live interface. The parameter is reserved.
            unsafe { task.Stop(0)? };
        }
        Ok(())
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        if self.get(name)?.is_some() {
            // SAFETY: a live interface and a valid string. The flags are reserved.
            unsafe { self.folder.DeleteTask(&BSTR::from(name), 0)? };
        }
        Ok(())
    }

    /// Whether the task may start.
    pub fn is_enabled(&self, name: &str) -> io::Result<bool> {
        let Some(task) = self.get(name)? else {
            return Ok(false);
        };
        // SAFETY: a live interface.
        let enabled: VARIANT_BOOL = unsafe { task.Enabled()? };
        Ok(enabled.as_bool())
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The tray task: at sign-in of this user, without elevation, restarted when it fails. The same
/// settings as the original's.
pub fn tray_xml(user_sid: &str, service_exe: &Path) -> String {
    let user = escape(user_sid);
    let program = escape(&service_exe.to_string_lossy());
    let folder = service_exe.parent().unwrap_or(Path::new(""));
    let folder = escape(&folder.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>VasleshKon system tray icon</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      <UserId>{user}</UserId>
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure>
      <Interval>PT1M</Interval>
      <Count>5</Count>
    </RestartOnFailure>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{program}</Command>
      <Arguments>--tray</Arguments>
      <WorkingDirectory>{folder}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>"#
    )
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::TaskScheduler::TASK_VALIDATE_ONLY;

    use super::*;

    fn task(program: &str, arguments: &str) -> Task {
        Task {
            xml: String::new(),
            running: false,
            program: program.into(),
            arguments: arguments.into(),
        }
    }

    #[test]
    fn only_our_own_programs_count_as_ours() {
        let exe = Path::new(r"C:\Program Files\VasleshKon\VasleshKon-service.exe");
        let quoted = r#""c:\program files\vasleshkon\vasleshkon-service.exe""#;
        assert!(task(quoted, "--tray").is_tray(exe));
        assert!(!task(quoted, "--tray --other").is_tray(exe));
        assert!(!task(r"C:\Other\VasleshKon-service.exe", "--tray").is_tray(exe));
        assert!(!task("", "").is_tray(exe));

        let root = Path::new(r"C:\Windows");
        let shell = r"C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe";
        let legacy = |shell, arguments| task(shell, arguments).is_legacy_proxy(root);
        let arguments = r#"-NoProfile -File "D:\My Tools\VasleshKon-proxy.ps1" -Mode auto"#;
        assert!(legacy(shell, arguments));
        assert!(!legacy(r"C:\Other\powershell.exe", arguments));
        assert!(legacy(
            shell,
            r"-File D:\Tools\VasleshKon-proxy.ps1 -Mode auto"
        ));
        // The name has to be the script that runs, not a word somewhere.
        for foreign in [
            r#"-File "D:\backup.ps1" -Copy "VasleshKon-proxy.ps1""#,
            r#"-File "D:\not-VasleshKon-proxy.ps1""#,
            r"-Command VasleshKon-proxy.ps1",
            r#"-Command "Get-Content D:\VasleshKon-proxy.ps1""#,
            r#"-File "D:\edit.ps1" D:\VasleshKon-proxy.ps1"#,
            "",
        ] {
            assert!(!legacy(shell, foreign), "{foreign}");
        }
    }

    /// Reads only. Windows itself registers tasks like these.
    #[test]
    fn reads_the_scheduler_without_changing_it() {
        let tasks = Tasks::connect().unwrap();
        assert_eq!(tasks.find("VasleshKon missing").unwrap(), None);
        assert!(!tasks.is_enabled("VasleshKon missing").unwrap());
        // Deleting or stopping what is not there is already done.
        tasks.delete("VasleshKon missing").unwrap();
        tasks.stop("VasleshKon missing").unwrap();
        let start = tasks.start("VasleshKon missing").unwrap_err();
        assert_eq!(start.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn every_existing_task_can_be_read() {
        let tasks = Tasks::connect().unwrap();
        // SAFETY: live interfaces, read only.
        let names: Vec<String> = unsafe {
            let all = tasks.folder.GetTasks(0).unwrap();
            let count = all.Count().unwrap();
            let item = |n: i32| all.get_Item(&VARIANT::from(n)).unwrap().Name().unwrap();
            (1..=count)
                .map(|n| String::from_utf16_lossy(&item(n)))
                .collect()
        };
        for name in &names {
            let task = tasks.find(name).unwrap().unwrap();
            assert!(task.xml.contains("<Task "), "{name}");
            let exe = Path::new(r"C:\Program Files\VasleshKon\VasleshKon-service.exe");
            // The PC that runs the tests may have VasleshKon itself.
            let own = name == "VasleshKon Tray";
            assert!(task.is_tray(exe) == own && !task.is_legacy_proxy(Path::new(r"C:\Windows")));
        }
        println!("{} tasks read", names.len());
    }

    /// The scheduler checks the definition and registers nothing.
    #[test]
    fn the_scheduler_accepts_the_tray_definition() {
        let tasks = Tasks::connect().unwrap();
        let validate = |xml: &str| {
            let none = VARIANT::default();
            // SAFETY: a live interface and valid strings. The flag forbids any change.
            unsafe {
                tasks.folder.RegisterTask(
                    &BSTR::from("VasleshKon validation"),
                    &BSTR::from(xml),
                    TASK_VALIDATE_ONLY.0,
                    &none,
                    &none,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &none,
                )
            }
        };
        let exe = Path::new(r"C:\A & <B>\VasleshKon-service.exe");
        // The local service account exists everywhere, so the name can be resolved.
        let xml = tray_xml("S-1-5-19", exe);
        if let Err(e) = validate(&xml) {
            // Validation returns no task, which the binding reports as an empty error.
            assert!(e.code().is_ok(), "{e:?}");
        }
        assert!(
            validate(&xml.replace("LeastPrivilege", "Whatever")).is_err_and(|e| e.code().is_err())
        );
        assert_eq!(tasks.find("VasleshKon validation").unwrap(), None);
    }

    #[test]
    fn special_characters_cannot_break_out_of_the_definition() {
        let xml = tray_xml(
            "S-1-5-21-1",
            Path::new(r"C:\A & <B>\VasleshKon-service.exe"),
        );
        assert!(xml.contains(r"<Command>C:\A &amp; &lt;B&gt;\VasleshKon-service.exe</Command>"));
        assert!(xml.contains(r"<WorkingDirectory>C:\A &amp; &lt;B&gt;</WorkingDirectory>"));
        assert_eq!(xml.matches("<UserId>S-1-5-21-1</UserId>").count(), 2);
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
    }
}
