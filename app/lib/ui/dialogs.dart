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
  '${_portIntro(owner)}'
      '${isService ? 'VasleshKon can stop this service and disable automatic '
                'startup. You can restart it later from Windows Services.' : 'VasleshKon can close this app. It may take the port again when '
                'it restarts. To use both apps, change the port in the other '
                'app.'}',
  'Stop and install',
  risky: true,
  closed: closed,
);

/// True when the user wants to try again.
Future<bool> showSharedPortBusy(BuildContext context, String owner) => _retry(
  context,
  'Port 443 is busy',
  '${_portIntro(owner)}'
      'This is a shared Windows process. VasleshKon will leave it running. '
      'Turn off the feature using this port and try again.',
);

/// True when the user wants to try again. [reason] is what the engine saw.
Future<bool> showHostsFileError(BuildContext context, {String reason = ''}) =>
    _retry(
      context,
      'Could not write to the hosts file',
      'Check Protection history in Windows Security and review file '
          'permissions.\n\nCompare the package SHA-256 hash with the official '
          'release. On a managed PC, contact your administrator.'
          '${_because(reason)}',
    );

/// True when the user wants to try again.
Future<bool> showProxyFailed(BuildContext context, {String reason = ''}) =>
    _retry(
      context,
      'Proxy failed to start',
      'Check the log for the process using port 443 and review Protection '
          'history in Windows Security.\n\nCompare the package SHA-256 hash '
          'with the official release.${_because(reason)}',
    );

Future<void> showUnsupportedPc(BuildContext context, List<String> reasons) =>
    _tell(context, 'Unsupported PC', reasons.join('\n'));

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

String _because(String reason) => reason.isEmpty ? '' : '\n\n$reason';

String _portIntro(String owner) =>
    'VasleshKon needs port 443. Another program is using it:\n$owner\n\n';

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

Future<bool> _retry(BuildContext context, String title, String body) =>
    _confirm(context, title, body, 'Try again', dismiss: 'Close');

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
      return _dialog(context, title, body, buttons);
    },
  );
}

Widget _dialog<T>(
  BuildContext context,
  String title,
  String body,
  List<_Button<T>> buttons,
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
