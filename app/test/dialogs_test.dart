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
  // Those that scroll with the text. Tab reaches them before the others.
  Map<String, Object?> inside,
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
  inside: {},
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
  inside: {},
  focused: focused,
  dismissed: false,
);

const _inside = {
  'Run diagnostics': FailureChoice.diagnose,
  'Copy debug report': FailureChoice.copyReport,
};

_Dialog _failed(FailureDialog failure, String title, {bool retry = true}) => (
  open: (c) => showFailure(c, failure),
  title: title,
  body: failure.text,
  buttons: {
    'Close': FailureChoice.close,
    if (retry) 'Try again': FailureChoice.retry,
  },
  inside: _inside,
  focused: retry ? 'Try again' : 'Close',
  dismissed: FailureChoice.close,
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
    inside: {},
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
  'port busy': _failed(FailureDialog.portBusy, 'Port 443 is busy'),
  'hosts file': _failed(
    FailureDialog.hostsFile,
    'Could not write to the hosts file',
  ),
  'DNS': _failed(FailureDialog.dns, 'Windows DNS configuration failed'),
  'Windows component': _failed(
    FailureDialog.windowsComponent,
    'A Windows component is not available',
  ),
  'not started': _failed(
    FailureDialog.notStarted,
    'VasleshKon could not start',
  ),
  'not stopped': _failed(FailureDialog.notStopped, 'VasleshKon could not stop'),
  'files missing': _failed(FailureDialog.filesMissing, 'Files are missing'),
  'permission': _failed(
    FailureDialog.permission,
    'Administrator rights are needed',
  ),
  'setup failed': _failed(
    FailureDialog.setupFailed,
    'Setup could not be completed',
  ),
  'setup unfinished': _failed(
    FailureDialog.setupUnfinished,
    'Setup did not finish',
  ),
  'unsupported': _failed(
    FailureDialog.unsupportedPc,
    'Unsupported PC',
    retry: false,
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
        final choices = {...dialog.inside, ...dialog.buttons};
        final labels = choices.keys.toList();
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
            choices[labels[(start + tabs) % labels.length]],
            reason: 'after $tabs tabs',
          );
        }
      });
    });
  }

  testWidgets('Page Down reads on while a button has focus', (tester) async {
    final context = await _pump(tester, width: 360, height: 480, scale: 2);
    showFailure(context, FailureDialog.hostsFile);
    await tester.pumpAndSettle();
    final position = _position(tester);
    expect(position.viewportDimension, greaterThan(100));
    expect(position.maxScrollExtent, greaterThan(0));

    await _key(tester, LogicalKeyboardKey.pageDown);
    expect(position.pixels, greaterThan(0));
  });

  test('only a busy port talks about the port or security software', () {
    final blame = RegExp('443|Protection history|Windows Security|SHA-256');
    for (final failure in FailureDialog.values) {
      expect(
        '${failure.title} ${failure.text}'.contains(blame),
        failure == FailureDialog.portBusy,
        reason: failure.name,
      );
    }
  });

  for (final width in [360.0, 1100.0]) {
    testWidgets('technical details open at $width', (tester) async {
      const detail = 'Step: DNS rule\nHRESULT 0x80041002 (WBEM_E_NOT_FOUND)';
      final context = await _pump(tester, width: width, scale: 2);
      showFailure(
        context,
        FailureDialog.windowsComponent,
        reason: 'The DNS client class is missing.',
        detail: detail,
      );
      await tester.pumpAndSettle();
      expect(
        find.textContaining('The DNS client class is missing.'),
        findsOneWidget,
      );
      expect(find.text(detail), findsNothing);

      final title = find.text('Technical details');
      await tester.ensureVisible(title);
      await tester.pumpAndSettle();
      await tester.tap(title);
      await tester.pumpAndSettle();
      expect(find.text(detail), findsOneWidget);
      expect(find.text('Try again').hitTestable(), findsOneWidget);
    });
  }

  for (final (width, scale) in [(360.0, 2.0), (1100.0, 1.0)]) {
    for (final (i, MapEntry(key: label, :value)) in _inside.entries.indexed) {
      testWidgets('$label by mouse and by Tab at $width', (tester) async {
        final context = await _pump(tester, width: width, scale: scale);
        var result = showFailure(context, FailureDialog.dns);
        await tester.pumpAndSettle();
        final button = find.widgetWithText(OutlinedButton, label);
        await tester.ensureVisible(button);
        await tester.pumpAndSettle();
        await tester.tap(button);
        await tester.pumpAndSettle();
        expect(await result, value);

        result = showFailure(context, FailureDialog.dns);
        await tester.pumpAndSettle();
        // The focus starts on Try again, the last button.
        for (var tabs = 0; tabs <= i; tabs++) {
          await _key(tester, LogicalKeyboardKey.tab);
        }
        expect(button.hitTestable(), findsOneWidget);
        await _key(tester, LogicalKeyboardKey.enter);
        expect(await result, value);
      });
    }
  }

  testWidgets('no technical text means no details', (tester) async {
    final context = await _pump(tester);
    showFailure(context, FailureDialog.setupFailed);
    await tester.pumpAndSettle();
    expect(find.text('Technical details'), findsNothing);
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
