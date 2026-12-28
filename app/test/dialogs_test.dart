import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/ui/dialogs.dart';
import 'package:vasleshkon/ui/theme.dart';

typedef _Dialog = ({
  Future<Object?> Function(BuildContext context) open,
  String title,
  String body,
  // Buttons in the original order, with what each returns.
  Map<String, Object?> buttons,
  String focused,
  Object? dismissed,
});

_Dialog _tell(
  Future<void> Function(BuildContext context) show,
  String title,
  String body,
) => (
  open: (c) async {
    await show(c);
    return null;
  },
  title: title,
  body: body,
  buttons: {'OK': null},
  focused: 'OK',
  dismissed: null,
);

_Dialog _ask(
  Future<bool> Function(BuildContext context) show,
  String title,
  String body,
  String dismiss,
  String action, {
  required String focused,
}) => (
  open: show,
  title: title,
  body: body,
  buttons: {dismiss: false, action: true},
  focused: focused,
  dismissed: false,
);

const _intro =
    'VasleshKon needs port 443. Another program is using it:\n'
    'service: W3SVC\n\n';

final _dialogs = <String, _Dialog>{
  'no services': _tell(
    showNoServices,
    'No services selected',
    'Select at least one service.',
  ),
  'conflicts': (
    open: (c) => askAboutConflicts(c, ['GoodbyeDPI', 'Zapret']),
    title: 'Conflicting software detected',
    body:
        'GoodbyeDPI, Zapret can interfere with VasleshKon.\n\nStop it now and '
        'disable automatic startup? Uninstall it to prevent future conflicts.',
    buttons: {
      'Cancel': ConflictChoice.cancel,
      'Install anyway': ConflictChoice.installAnyway,
      'Stop and install': ConflictChoice.stopAndInstall,
    },
    focused: 'Cancel',
    dismissed: ConflictChoice.cancel,
  ),
  'port held by a service': _ask(
    (c) => confirmFreePort(c, owner: 'service: W3SVC', isService: true),
    'Port 443 is busy',
    '${_intro}VasleshKon can stop this service and disable automatic startup. '
        'You can restart it later from Windows Services.',
    'Cancel',
    'Stop and install',
    focused: 'Cancel',
  ),
  'port held by an app': _ask(
    (c) => confirmFreePort(c, owner: 'service: W3SVC', isService: false),
    'Port 443 is busy',
    '${_intro}VasleshKon can close this app. It may take the port again when '
        'it restarts. To use both apps, change the port in the other app.',
    'Cancel',
    'Stop and install',
    focused: 'Cancel',
  ),
  'shared port owner': _ask(
    (c) => showSharedPortBusy(c, 'service: W3SVC'),
    'Port 443 is busy',
    '${_intro}This is a shared Windows process. VasleshKon will leave it '
        'running. Turn off the feature using this port and try again.',
    'Close',
    'Try again',
    focused: 'Try again',
  ),
  'hosts file': _ask(
    showHostsFileError,
    'Could not write to the hosts file',
    'Check Protection history in Windows Security and review file permissions.'
        '\n\nCompare the package SHA-256 hash with the official release. On a '
        'managed PC, contact your administrator.',
    'Close',
    'Try again',
    focused: 'Try again',
  ),
  'proxy failed': _ask(
    showProxyFailed,
    'Proxy failed to start',
    'Check the log for the process using port 443 and review Protection '
        'history in Windows Security.\n\nCompare the package SHA-256 hash with '
        'the official release.',
    'Close',
    'Try again',
    focused: 'Try again',
  ),
  'unsupported': _tell(
    (c) => showUnsupportedPc(c, ['Windows 7 is too old.', '32-bit Windows.']),
    'Unsupported PC',
    'Windows 7 is too old.\n32-bit Windows.',
  ),
  'repair Discord': _ask(
    confirmRepairDiscord,
    'Repair Discord?',
    'Discord will restart and disconnect any voice call. Your account and '
        'messages will stay intact.',
    'Cancel',
    'Repair',
    focused: 'Cancel',
  ),
  'clear log': _ask(
    confirmClearLog,
    'Clear the log?',
    'This permanently deletes your connection history.',
    'Cancel',
    'Clear',
    focused: 'Cancel',
  ),
  'uninstall': _ask(
    confirmUninstall,
    'Uninstall VasleshKon?',
    'This removes the proxy, startup entry, DNS rule and hosts entries. '
        'Selected services will use your regular connection.',
    'Cancel',
    'Uninstall',
    focused: 'Cancel',
  ),
  'Discord diagnostics': _ask(
    (c) => showDiscordDiagnostics(c, 'Updater: stuck'),
    'Discord diagnostics',
    'Review the summary before copying it into your connection report.'
        '\n\nUpdater: stuck',
    'Close',
    'Copy summary',
    focused: 'Copy summary',
  ),
  'copy failed': _tell(
    showCopyFailed,
    'Could not copy',
    'Reopen Discord diagnostics and try again.',
  ),
  'issue form': _ask(
    confirmOpenIssueForm,
    'Report copied',
    'GitHub will open the issue form. Paste the report with Ctrl+V and submit '
        'it.\n\nYou can create a free GitHub account if you need one.',
    'Cancel',
    'Open GitHub',
    focused: 'Open GitHub',
  ),
  'still working': _tell(
    showStillWorking,
    'Still working',
    'Please wait for the operation to finish. It should only take a few '
        'seconds.',
  ),
};

Future<BuildContext> _pump(
  WidgetTester tester, {
  double width = 1100,
  double height = 640,
  double scale = 1,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = Size(width, height);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  late BuildContext context;
  await tester.pumpWidget(
    MaterialApp(
      theme: appTheme(),
      home: Builder(
        builder: (c) {
          context = c;
          return const Scaffold();
        },
      ),
    ),
  );
  return context;
}

ScrollPosition _position(WidgetTester tester) => tester
    .state<ScrollableState>(
      find.descendant(
        of: find.byType(AlertDialog),
        matching: find.byType(Scrollable),
      ),
    )
    .position;

Future<void> _key(WidgetTester tester, LogicalKeyboardKey key) async {
  await tester.sendKeyEvent(key);
  await tester.pumpAndSettle();
}

void main() {
  for (final MapEntry(key: name, value: dialog) in _dialogs.entries) {
    group(name, () {
      Future<Future<Object?>> open(
        WidgetTester tester, {
        double width = 1100,
        double scale = 1,
      }) async {
        final context = await _pump(tester, width: width, scale: scale);
        final result = dialog.open(context);
        await tester.pumpAndSettle();
        return result;
      }

      for (final width in [360.0, 1100.0]) {
        for (final scale in [1.0, 2.0]) {
          testWidgets('fits $width at text $scale', (tester) async {
            // A layout overflow fails the test by itself.
            await open(tester, width: width, scale: scale);
            expect(find.text(dialog.title), findsOneWidget);
            expect(find.text(dialog.body), findsOneWidget);
            expect([
              for (final button in tester.widgetList<FilledButton>(
                find.byType(FilledButton),
              ))
                (button.child! as Text).data,
            ], dialog.buttons.keys);
            for (final label in dialog.buttons.keys) {
              expect(find.text(label).hitTestable(), findsOneWidget);
            }
            // Buttons must not squeeze the text out of sight.
            final position = _position(tester);
            expect(
              position.viewportDimension,
              greaterThanOrEqualTo(
                (position.maxScrollExtent + position.viewportDimension).clamp(
                  0,
                  100,
                ),
              ),
            );
          });
        }
      }

      for (final MapEntry(key: label, :value) in dialog.buttons.entries) {
        testWidgets('$label returns its choice', (tester) async {
          final result = await open(tester);
          await tester.tap(find.widgetWithText(FilledButton, label));
          await tester.pumpAndSettle();
          expect(await result, value);
          expect(find.byType(AlertDialog), findsNothing);
        });
      }

      testWidgets('Escape cancels', (tester) async {
        final result = await open(tester);
        await _key(tester, LogicalKeyboardKey.escape);
        expect(find.byType(AlertDialog), findsNothing);
        expect(await result, dialog.dismissed);
      });

      testWidgets('a click outside cancels', (tester) async {
        final result = await open(tester);
        await tester.tapAt(const Offset(5, 5));
        await tester.pumpAndSettle();
        expect(find.byType(AlertDialog), findsNothing);
        expect(await result, dialog.dismissed);
      });

      testWidgets('Enter and Tab follow the focus order', (tester) async {
        final labels = dialog.buttons.keys.toList();
        final start = labels.indexOf(dialog.focused);
        // Enter alone presses the default, then Tab moves along the row.
        for (var tabs = 0; tabs < labels.length; tabs++) {
          final result = await open(tester);
          for (var i = 0; i < tabs; i++) {
            await _key(tester, LogicalKeyboardKey.tab);
          }
          await _key(tester, LogicalKeyboardKey.enter);
          expect(
            await result,
            dialog.buttons[labels[(start + tabs) % labels.length]],
            reason: 'after $tabs tabs',
          );
        }
      });
    });
  }

  testWidgets('Page Down reads on while a button has focus', (tester) async {
    final context = await _pump(tester, width: 360, height: 480, scale: 2);
    showHostsFileError(context);
    await tester.pumpAndSettle();
    final position = _position(tester);
    expect(position.viewportDimension, greaterThan(100));
    expect(position.maxScrollExtent, greaterThan(0));

    await _key(tester, LogicalKeyboardKey.pageDown);
    expect(position.pixels, greaterThan(0));
  });

  testWidgets('a dialog is announced by its title', (tester) async {
    final handle = tester.ensureSemantics();
    final context = await _pump(tester);
    confirmUninstall(context);
    await tester.pumpAndSettle();
    expect(find.bySemanticsLabel('Uninstall VasleshKon?'), findsWidgets);
    expect(
      tester.getSemantics(find.widgetWithText(FilledButton, 'Cancel')),
      isSemantics(label: 'Cancel', isButton: true, isFocused: true),
    );
    handle.dispose();
  });
}
