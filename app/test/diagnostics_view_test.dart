import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/features/diagnostics/view.dart';
import 'package:vasleshkon/ui/shell.dart';
import 'package:vasleshkon/ui/theme.dart';

const _rows = [
  Entry(EntryKind.heading, 'Discord'),
  Entry(EntryKind.ok, 'splitsni', value: 'works'),
  Entry(EntryKind.bad, 'A very long method name that has to wrap', value: 'no'),
  Entry(EntryKind.info, 'Finished.'),
];

const _checkRows = [
  Entry(EntryKind.heading, 'Windows'),
  Entry(EntryKind.ok, 'WMI service', value: 'PASS'),
  Entry(EntryKind.bad, 'DNS rule provider', value: 'FAIL'),
];

const _states =
    <String, ({DiagnosticsViewModel model, String start, List<String> on})>{
      'empty': (model: DiagnosticsViewModel(), start: 'Start test', on: []),
      'filled': (
        model: DiagnosticsViewModel(
          available: true,
          hasRun: true,
          canStart: true,
          canCopy: true,
          canReport: true,
          canDiscord: true,
          rows: _rows,
          hint: 'Report copied.',
          check: CheckViewModel(
            hasRun: true,
            canReport: true,
            rows: _checkRows,
            hint: 'Debug report copied.',
          ),
        ),
        start: 'Try again',
        on: [
          'Try again',
          'Copy report',
          'Report an issue',
          'Discord diagnostics',
          'Check again',
          'Copy debug report',
          'Export report',
        ],
      ),
      'busy': (
        model: DiagnosticsViewModel(
          available: true,
          running: true,
          canStart: true,
          canDiscord: true,
          rows: _rows,
        ),
        start: 'Testing...',
        on: ['Discord diagnostics'],
      ),
      'error': (
        model: DiagnosticsViewModel(
          available: true,
          hasRun: true,
          canStart: true,
          canDiscord: true,
          error: 'Test failed: the engine stopped responding.',
        ),
        start: 'Try again',
        on: ['Try again', 'Discord diagnostics', 'Check Windows'],
      ),
      'checking': (
        model: DiagnosticsViewModel(
          available: true,
          canStart: true,
          check: CheckViewModel(
            running: true,
            canCancel: true,
            rows: _checkRows,
          ),
        ),
        start: 'Start test',
        on: ['Cancel'],
      ),
      'check error': (
        model: DiagnosticsViewModel(
          available: true,
          canStart: true,
          check: CheckViewModel(
            hasRun: true,
            canReport: true,
            error: 'The operation did not finish successfully.',
          ),
        ),
        start: 'Start test',
        on: ['Start test', 'Check again', 'Copy debug report', 'Export report'],
      ),
    };

final _calls = <DiagnosticsAction>[];

Future<void> _pump(
  WidgetTester tester,
  DiagnosticsViewModel model, {
  double width = 1100,
  double scale = 1,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = Size(width, 700);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  _calls.clear();
  await tester.pumpWidget(
    MaterialApp(
      theme: appTheme(),
      home: Scaffold(
        body: DiagnosticsView(model: model, onAction: _calls.add),
      ),
    ),
  );
}

void main() {
  for (final MapEntry(key: name, value: state) in _states.entries) {
    for (final width in [360.0, 1100.0]) {
      for (final scale in [1.0, 2.0]) {
        testWidgets('$name at $width, text $scale', (tester) async {
          // A layout overflow fails the test by itself.
          await _pump(tester, state.model, width: width, scale: scale);
          expect(find.text(state.start), findsOneWidget);
          expect([
            for (final button in tester.widgetList<FilledButton>(
              find.byType(FilledButton),
            ))
              if (button.onPressed != null) (button.child! as Text).data,
          ], state.on);
          expect(
            find.text('Not available yet'),
            state.model.available ? findsNothing : findsOneWidget,
          );
          expect(
            find.textContaining('Results will appear here.'),
            state.model.rows.isEmpty ? findsOneWidget : findsNothing,
          );
          final check = state.model.check;
          expect(
            find.byType(EntryRow),
            findsNWidgets(state.model.rows.length + check.rows.length),
          );
          expect(
            find.byType(LinearProgressIndicator),
            state.model.running || check.running
                ? findsOneWidget
                : findsNothing,
          );
          for (final text in [state.model.error, check.error, check.hint]) {
            if (text.isNotEmpty) expect(find.text(text), findsOneWidget);
          }
        });
      }
    }
  }

  for (final width in [360.0, 1100.0]) {
    testWidgets('keyboard reaches actions in order at $width', (tester) async {
      await _pump(tester, _states['filled']!.model, width: width);
      for (var i = 0; i < 7; i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
      }
      // Cancel only exists while something runs.
      expect(_calls, [
        for (final action in DiagnosticsAction.values)
          if (action != DiagnosticsAction.cancel) action,
      ]);
    });
  }

  testWidgets('title, results and buttons have semantics', (tester) async {
    final handle = tester.ensureSemantics();
    await _pump(tester, _states['filled']!.model);
    expect(
      tester.getSemantics(find.text('What works on your network?')),
      isSemantics(label: 'What works on your network?', isHeader: true),
    );
    // The icon reads out, so the result does not depend on color.
    expect(find.bySemanticsLabel('OK\nsplitsni\nworks'), findsOneWidget);
    expect(
      tester.getSemantics(find.widgetWithText(FilledButton, 'Copy report')),
      isSemantics(label: 'Copy report', isButton: true, isEnabled: true),
    );
    handle.dispose();
  });
}
