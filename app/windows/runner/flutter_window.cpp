#include "flutter_window.h"

#include <optional>
#include <filesystem>
#include <shellapi.h>
#include <dwmapi.h>
#include <flutter/method_channel.h>
#include <flutter/standard_method_codec.h>

#include "flutter/generated_plugin_registrant.h"

namespace {
constexpr UINT kAdvancedMenu = 0x1C00;
constexpr UINT_PTR kTrayTimer = 0x564B;
HWND TrayWindow() {
  return FindWindowW(L"VasleshKonTray", L"VasleshKonTray");
}

// The sign-in task normally owns the tray. Manual launches and users who
// disabled Auto start need an icon for this session as well.
bool StartTray() {
  if (TrayWindow()) return true;
  wchar_t path[32768];
  const DWORD len = GetModuleFileNameW(nullptr, path, ARRAYSIZE(path));
  if (!len || len == ARRAYSIZE(path)) return false;
  const auto folder = std::filesystem::path(path).parent_path();
  const auto exe = folder / L"VasleshKon-service.exe";
  std::wstring args = L"\"" + exe.wstring() + L"\" --app-tray";
  STARTUPINFOW startup = {};
  startup.cb = sizeof(startup);
  PROCESS_INFORMATION process = {};
  if (!CreateProcessW(exe.c_str(), args.data(), nullptr, nullptr, FALSE, 0,
                      nullptr, folder.c_str(), &startup, &process)) return false;
  CloseHandle(process.hThread);
  CloseHandle(process.hProcess);
  return true;
}

bool HasIcon() {
  NOTIFYICONIDENTIFIER icon = {};
  icon.cbSize = sizeof(icon);
  icon.hWnd = TrayWindow();
  icon.uID = 1;
  RECT bounds;
  return icon.hWnd && SUCCEEDED(Shell_NotifyIconGetRect(&icon, &bounds));
}
}  // namespace

FlutterWindow::FlutterWindow(const flutter::DartProject& project)
    : project_(project) {}

FlutterWindow::~FlutterWindow() {}

void FlutterWindow::HideToTray() {
  HWND hwnd = GetHandle();
  if (HasIcon()) {
    KillTimer(hwnd, kTrayTimer);
    hiding_ = false;
    ShowWindow(hwnd, SW_HIDE);
    return;
  }
  if (!hiding_ && StartTray() && SetTimer(hwnd, kTrayTimer, 100, nullptr)) {
    hiding_ = true;
    attempts_ = 0;
    return;
  }
  if (hiding_ && ++attempts_ < 25) return;
  KillTimer(hwnd, kTrayTimer);
  hiding_ = false;
  // Never leave an inaccessible window if the shell or tray fails.
  ShowWindow(hwnd, SW_MINIMIZE);
}

bool FlutterWindow::OnCreate() {
  if (!Win32Window::OnCreate()) {
    return false;
  }

  RECT frame = GetClientArea();

  // The size here must match the window dimensions to avoid unnecessary surface
  // creation / destruction in the startup path.
  flutter_controller_ = std::make_unique<flutter::FlutterViewController>(
      frame.right - frame.left, frame.bottom - frame.top, project_);
  // Ensure that basic setup of the controller was successful.
  if (!flutter_controller_->engine() || !flutter_controller_->view()) {
    return false;
  }
  RegisterPlugins(flutter_controller_->engine());
  flutter::MethodChannel<> window(flutter_controller_->engine()->messenger(),
                                  "vasleshkon/window",
                                  &flutter::StandardMethodCodec::GetInstance());
  window.SetMethodCallHandler([this](const auto& call, auto result) {
    const auto hwnd = GetHandle();
    const auto& action = call.method_name();
    if (action == "close") {
      // Flutter handles WM_CLOSE so it can still veto closing during setup.
      PostMessageW(hwnd, WM_CLOSE, 0, 0);
    } else if (action == "minimize") {
      HideToTray();
    } else if (action == "exitTray") {
      exit_requested_ = true;
      if (auto tray = TrayWindow()) PostMessageW(tray, WM_CLOSE, 0, 0);
    } else if (action == "ensureTray") {
      if (!exit_requested_) StartTray();
    } else if (action == "maximizeOrRestore") {
      PostMessageW(hwnd, WM_SYSCOMMAND, IsZoomed(hwnd) ? SC_RESTORE : SC_MAXIMIZE, 0);
    } else if (action == "drag") {
      POINT cursor;
      if ((GetKeyState(VK_LBUTTON) & 0x8000) && GetCursorPos(&cursor)) {
        ReleaseCapture();
        PostMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION,
                     MAKELPARAM(cursor.x, cursor.y));
      }
    } else {
      result->NotImplemented();
      return;
    }
    result->Success();
  });
  flutter::MethodChannel<> appearance(flutter_controller_->engine()->messenger(),
                                      "vasleshkon/appearance",
                                      &flutter::StandardMethodCodec::GetInstance());
  appearance.SetMethodCallHandler([this](const auto& call, auto result) {
    if (call.method_name() != "dark" && call.method_name() != "light") {
      result->NotImplemented();
      return;
    }
    const BOOL dark = call.method_name() == "dark";
    DwmSetWindowAttribute(GetHandle(), DWMWA_USE_IMMERSIVE_DARK_MODE, &dark, sizeof(dark));
    result->Success();
  });
  if (HMENU menu = GetSystemMenu(GetHandle(), FALSE)) {
    InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, kAdvancedMenu, L"Advanced settings");
    InsertMenuW(menu, 1, MF_BYPOSITION | MF_SEPARATOR, 0, nullptr);
  }
  SetChildContent(flutter_controller_->view()->GetNativeWindow());

  flutter_controller_->engine()->SetNextFrameCallback([&]() {
    this->Show();
  });

  // Flutter can complete the first frame before the "show window" callback is
  // registered. The following call ensures a frame is pending to ensure the
  // window is shown. It is a no-op if the first frame hasn't completed yet.
  flutter_controller_->ForceRedraw();

  return true;
}

void FlutterWindow::OnDestroy() {
  if (flutter_controller_) {
    flutter_controller_ = nullptr;
  }

  Win32Window::OnDestroy();
}

LRESULT
FlutterWindow::MessageHandler(HWND hwnd, UINT const message,
                              WPARAM const wparam,
                              LPARAM const lparam) noexcept {
  if (message == WM_SYSCOMMAND && (wparam & 0xFFF0) == SC_MINIMIZE) {
    HideToTray();
    return 0;
  }
  if (message == WM_TIMER && wparam == kTrayTimer) {
    if (hiding_) HideToTray();
    return 0;
  }
  if (message == WM_CLOSE || message == WM_DESTROY) {
    hiding_ = false;
    KillTimer(hwnd, kTrayTimer);
  }
  // Give Flutter, including plugins, an opportunity to handle window messages.
  if (flutter_controller_) {
    std::optional<LRESULT> result =
        flutter_controller_->HandleTopLevelWindowProc(hwnd, message, wparam,
                                                      lparam);
    if (result) {
      return *result;
    }
  }

  if (flutter_controller_ && (message == kAdvanced ||
      (message == WM_SYSCOMMAND && (wparam & 0xFFF0) == kAdvancedMenu))) {
    flutter::MethodChannel<> navigation(flutter_controller_->engine()->messenger(),
                                        "vasleshkon/navigation",
                                        &flutter::StandardMethodCodec::GetInstance());
    navigation.InvokeMethod("advanced", nullptr);
    return 0;
  }

  switch (message) {
    case WM_FONTCHANGE:
      flutter_controller_->engine()->ReloadSystemFonts();
      break;
  }

  return Win32Window::MessageHandler(hwnd, message, wparam, lparam);
}
