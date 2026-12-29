import 'package:material_ui/material_ui.dart';

import 'theme.dart';

// The dialogs of the original window. Each returns what the user chose.
// Escape, an outside click and going back all count as cancel.

enum ExitChoice { hide, exit }

Future<ExitChoice?> confirmExit(BuildContext context) => _show<ExitChoice>(
  context,
  'Exit Vaslesh Kon?',
  'Exit stops the connection and closes the tray icon. Choose Hide to keep Vaslesh Kon running in the background.',
  const [
    _Button('Hide', ExitChoice.hide, tone: _Tone.primary, focused: true),
    _Button('Exit', ExitChoice.exit, tone: _Tone.danger),
  ],
);

Future<void> showExitFailed(BuildContext context) => _tell(
  context,
  'Could not confirm the service stopped',
  'Vaslesh Kon is still open. Check the connection status and try again.',
);

enum ConflictChoice { cancel, installAnyway, stopAndInstall }

Future<void> showNoServices(BuildContext context) =>
    _tell(context, 'No services selected', 'Select at least one service.');

Future<ConflictChoice> askAboutConflicts(
  BuildContext context,
  List<String> names, {
  Future<void>? closed,
}) async =>
    await _show<ConflictChoice>(
      context,
      'Conflicting software detected',
      '${names.join(', ')} can interfere with VasleshKon.\n\n'
          'Stop it now and disable automatic startup? Uninstall it to prevent '
          'future conflicts.',
      const [
        _Button('Cancel', ConflictChoice.cancel, focused: true),
        _Button('Install anyway', ConflictChoice.installAnyway),
        _Button(
          'Stop and install',
          ConflictChoice.stopAndInstall,
          tone: _Tone.primary,
        ),
      ],
      closed: closed,
    ) ??
    ConflictChoice.cancel;

/// True when the user wants [owner] stopped and the install continued.
Future<bool> confirmFreePort(
  BuildContext context, {
  required String owner,
  required bool isService,
  Future<void>? closed,
}) => _confirm(
  context,
  'Port 443 is busy',
  'VasleshKon needs port 443. Another program is using it:\n$owner\n\n'
      '${isService ? 'VasleshKon can stop this service and disable automatic '
                'startup. You can restart it later from Windows Services.' : 'VasleshKon can close this app. It may take the port again when '
                'it restarts. To use both apps, change the port in the other '
                'app.'}',
  'Stop and install',
  risky: true,
  closed: closed,
);

/// The failed changes that get a dialog, and what it says. A [text] never names
/// a cause that the engine did not find. That is what its reason is for.
enum FailureDialog {
  portBusy(
    'Port 443 is busy',
    'VasleshKon needs port 443, but another program is using it. Close that '
        'program or turn off the feature that uses the port, then try again.',
  ),
  hostsFile(
    'Could not write to the hosts file',
    'Windows did not accept the change to the hosts file. Close programs that '
        'edit or lock this file and try again. On a managed PC, contact your '
        'administrator.',
  ),
  dns(
    'Windows DNS configuration failed',
    'Windows did not accept the DNS change that VasleshKon needs. Restart the '
        'PC and try again. On a managed PC, contact your administrator.',
  ),
  windowsComponent(
    'A Windows component is not available',
    'A part of Windows that VasleshKon needs is missing, blocked or not '
        'answering. Restart the PC and try again. If it fails again, run '
        'diagnostics to see which part it is.',
  ),
  notStarted(
    'VasleshKon could not start',
    'The VasleshKon service did not start. Try again. If it fails again, run '
        'diagnostics to look for the cause.',
  ),
  notStopped(
    'VasleshKon could not stop',
    'The VasleshKon service did not stop. Try again. If it fails again, '
        'restart the PC.',
  ),
  filesMissing(
    'Files are missing',
    'A file that VasleshKon needs is not there. Download VasleshKon again from '
        'our GitHub page, extract or install all of it and try again.',
  ),
  permission(
    'Administrator rights are needed',
    'Windows did not allow this change. Try again and choose Yes when Windows '
        'asks. On a managed PC, contact your administrator.',
  ),
  setupFailed(
    'Setup could not be completed',
    'One step failed, so everything was put back as it was. Try again. If it '
        'fails again, run diagnostics to look for the cause.',
  ),
  setupUnfinished(
    'Setup did not finish',
    'VasleshKon could neither finish the setup nor undo all of it. Restart the '
        'PC and try again to repair it.',
  ),
  unsupportedPc(
    'Unsupported PC',
    'VasleshKon needs Windows 10 version 1809 or later, or Windows 11.',
    canRetry: false,
  );

  const FailureDialog(this.title, this.text, {this.canRetry = true});

  final String title;
  final String text;
  final bool canRetry;
}

enum FailureChoice { close, diagnose, copyReport, retry }

/// [reason] is what the engine saw, and [detail] its technical text.
Future<FailureChoice> showFailure(
  BuildContext context,
  FailureDialog failure, {
  String reason = '',
  String detail = '',
}) async =>
    await _show<FailureChoice>(
      context,
      failure.title,
      reason.isEmpty ? failure.text : '${failure.text}\n\n$reason',
      [
        _Button(
          'Close',
          FailureChoice.close,
          tone: failure.canRetry ? _Tone.plain : _Tone.primary,
          focused: !failure.canRetry,
        ),
        if (failure.canRetry)
          const _Button(
            'Try again',
            FailureChoice.retry,
            tone: _Tone.primary,
            focused: true,
          ),
      ],
      detail: detail,
      inside: const [
        _Button('Run diagnostics', FailureChoice.diagnose),
        _Button('Copy debug report', FailureChoice.copyReport),
      ],
    ) ??
    FailureChoice.close;

Future<bool> confirmRepairDiscord(BuildContext context) => _confirm(
  context,
  'Repair Discord?',
  'Discord will restart and disconnect any voice call. Your account and '
      'messages will stay intact.',
  'Repair',
  risky: true,
);

Future<bool> confirmClearLog(BuildContext context) => _confirm(
  context,
  'Clear the log?',
  'This permanently deletes your connection history.',
  'Clear',
  tone: _Tone.danger,
  risky: true,
);

Future<bool> confirmUninstall(BuildContext context) => _confirm(
  context,
  'Uninstall VasleshKon?',
  'This removes the proxy, startup entry, DNS rule and hosts entries. Selected '
      'services will use your regular connection.',
  'Uninstall',
  tone: _Tone.danger,
  risky: true,
);

/// True when the user wants [summary] copied.
Future<bool> showDiscordDiagnostics(BuildContext context, String summary) =>
    _confirm(
      context,
      'Discord diagnostics',
      'Review the summary before copying it into your connection report.'
          '\n\n$summary',
      'Copy summary',
      dismiss: 'Close',
    );

Future<void> showCopyFailed(BuildContext context) => _tell(
  context,
  'Could not copy',
  'Reopen Discord diagnostics and try again.',
);

/// True when the user wants the issue form opened.
Future<bool> confirmOpenIssueForm(BuildContext context) => _confirm(
  context,
  'Report copied',
  'GitHub will open the issue form. Paste the report with Ctrl+V and submit '
      'it.\n\nYou can create a free GitHub account if you need one.',
  'Open GitHub',
);

Future<void> showTestFirst(BuildContext context) => _tell(
  context,
  'Run a test first',
  'The report includes your test results. Click Start test, then report the '
      'issue.',
);

Future<void> showStillWorking(BuildContext context) => _tell(
  context,
  'Still working',
  'Please wait for the operation to finish. It should only take a few seconds.',
);

enum _Tone { plain, primary, danger }

class _Button<T> {
  const _Button(
    this.label,
    this.value, {
    this.tone = _Tone.plain,
    this.focused = false,
  });

  final String label;
  final T value;
  final _Tone tone;

  /// Pressed by Enter as soon as the dialog opens.
  final bool focused;
}

/// A [risky] action starts with the focus on the way out instead.
Future<bool> _confirm(
  BuildContext context,
  String title,
  String body,
  String action, {
  String dismiss = 'Cancel',
  _Tone tone = _Tone.primary,
  bool risky = false,
  Future<void>? closed,
}) async =>
    await _show<bool>(context, title, body, [
      _Button(dismiss, false, focused: risky),
      _Button(action, true, tone: tone, focused: !risky),
    ], closed: closed) ??
    false;

Future<void> _tell(BuildContext context, String title, String body) =>
    _show<void>(context, title, body, const [
      _Button('OK', null, tone: _Tone.primary, focused: true),
    ]);

Future<T?> _show<T>(
  BuildContext context,
  String title,
  String body,
  List<_Button<T>> buttons, {
  Future<void>? closed,
  String detail = '',
  List<_Button<T>> inside = const [],
}) {
  Route<Object?>? route;
  return showDialog<T>(
    context: context,
    barrierColor: const Color(0xAA08090B),
    builder: (context) {
      if (route == null) {
        route = ModalRoute.of(context);
        closed?.then((_) {
          if (route!.isActive) route!.navigator!.removeRoute(route!);
        });
      }
      return _dialog(context, title, body, buttons, detail, inside);
    },
  );
}

/// The [inside] buttons scroll with the text, so they never crowd it out.
Widget _dialog<T>(
  BuildContext context,
  String title,
  String body,
  List<_Button<T>> buttons,
  String detail,
  List<_Button<T>> inside,
) => AlertDialog(
  backgroundColor: context.panel,
  shape: RoundedRectangleBorder(
    side: BorderSide(color: context.line),
    borderRadius: BorderRadius.circular(12),
  ),
  insetPadding: const EdgeInsets.all(16),
  contentPadding: const EdgeInsets.fromLTRB(28, 26, 28, 22),
  actionsPadding: const EdgeInsets.fromLTRB(28, 0, 28, 26),
  actionsOverflowButtonSpacing: 10,
  semanticLabel: title,
  // The title scrolls with the text: fixed, large text leaves no room to
  // read on a small window.
  content: SizedBox(
    width: 424,
    // Primary lets Page Down scroll while a button has focus.
    child: SingleChildScrollView(
      primary: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Text(
              title,
              style: const TextStyle(
                fontFamily: headingFont,
                fontSize: 21,
                fontWeight: FontWeight.w600,
              ),
            ),
          ),
          const SizedBox(height: 10),
          Text(body, style: TextStyle(fontSize: 13.5, color: context.muted)),
          if (detail.isNotEmpty)
            ExpansionTile(
              tilePadding: EdgeInsets.zero,
              childrenPadding: const EdgeInsets.only(bottom: 8),
              // A short text would otherwise sit in the middle.
              expandedAlignment: Alignment.centerLeft,
              shape: const Border(),
              collapsedShape: const Border(),
              textColor: context.ink,
              iconColor: context.orangeInk,
              title: const Text(
                'Technical details',
                style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600),
              ),
              children: [
                Text(
                  detail,
                  style: TextStyle(fontSize: 12.5, color: context.muted),
                ),
              ],
            ),
          if (inside.isNotEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 14),
              child: Wrap(
                spacing: 10,
                runSpacing: 10,
                children: [
                  for (final button in inside)
                    OutlinedButton(
                      style: OutlinedButton.styleFrom(
                        foregroundColor: context.ink,
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(12),
                        ),
                      ),
                      onPressed: () => Navigator.pop(context, button.value),
                      child: Text(button.label),
                    ),
                ],
              ),
            ),
        ],
      ),
    ),
  ),
  actions: [
    for (final button in buttons)
      FilledButton(
        autofocus: button.focused,
        style: switch (button.tone) {
          _Tone.plain => secondaryButton(context),
          _Tone.primary => null,
          _Tone.danger => dangerButton(context),
        },
        onPressed: () => Navigator.pop(context, button.value),
        child: Text(button.label),
      ),
  ],
);
