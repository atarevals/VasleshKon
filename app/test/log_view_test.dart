import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/features/log/view.dart';
import 'package:vasleshkon/ui/shell.dart';
import 'package:vasleshkon/ui/theme.dart';

const _entries = [
  Entry(EntryKind.ok, 'discord.com connected', time: '12:04:31'),
  Entry(
    EntryKind.bad,
    'gateway.discord.gg did not answer after the hostname was split',
    time: '12:04:33',
  ),
];

const _filled = LogViewModel(
  available: true,
  entries: _entries,
  summary: 'Recent activity includes 1 connection and 1 issue.',
);

const _states = <String, ({LogViewModel model, String? text})>{
  'unavailable': (model: LogViewModel(), text: 'Not available yet'),
  'empty': (
    model: LogViewModel(
      available: true,
      summary: 'Connections will appear here as the proxy runs.',
      entries: [Entry(EntryKind.info, 'No entries yet.')],
    ),
    text: 'No entries yet.',
  ),
  'filled': (
    model: _filled,
    text: 'Recent activity includes 1 connection and 1 issue.',
  ),
  'busy': (model: LogViewModel(available: true, busy: true), text: null),
  'error': (
    model: LogViewModel(available: true, error: 'The log could not be read.'),
    text: 'The log could not be read.',
  ),
};

final _calls = <String>[];

Future<void> _pump(
  WidgetTester tester,
  LogViewModel model, {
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
        body: LogView(
          model: model,
          onFilter: () => _calls.add('filter'),
          onCopy: () => _calls.add('copy'),
          onRefresh: () => _calls.add('refresh'),
        ),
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
          final model = state.model;
          await _pump(tester, model, width: width, scale: scale);
          if (state.text case final text?) {
            expect(find.text(text), findsOneWidget);
          }
          final buttons = tester.widgetList<FilledButton>(
            find.byType(FilledButton),
          );
          expect(
            buttons.map((b) => b.onPressed != null),
            everyElement(model.available && !model.busy),
          );
          expect(
            find.byType(LinearProgressIndicator),
            model.busy ? findsOneWidget : findsNothing,
          );
          // Busy, failed and unwired pages make no claim about the log.
          if (!model.available || model.busy || model.error.isNotEmpty) {
            expect(find.byType(EntryRow), findsNothing);
            expect(find.textContaining('ecent'), findsNothing);
          }
        });
      }
    }
  }

  for (final width in [360.0, 1100.0]) {
    testWidgets('a very long log line wraps whole at $width', (tester) async {
      // One unbroken word, as a long host name or path would be.
      final line = 'x' * 1500;
      await _pump(
        tester,
        LogViewModel(
          available: true,
          entries: [Entry(EntryKind.bad, line, time: '12:00:00')],
        ),
        width: width,
        scale: 2,
      );
      final text = tester.renderObject<RenderParagraph>(find.text(line));
      expect(text.didExceedMaxLines, isFalse);
      expect(tester.getSize(find.text(line)).width, lessThanOrEqualTo(width));
      expect(
        text.getMaxIntrinsicHeight(text.size.width),
        lessThanOrEqualTo(text.size.height + 1),
      );
    });
  }

  testWidgets('filter label and copy confirmation', (tester) async {
    await _pump(
      tester,
      const LogViewModel(
        available: true,
        issuesOnly: true,
        summary: 'All 3 recent connections succeeded.',
      ),
    );
    expect(find.text('Show all'), findsOneWidget);
    expect(find.text('All 3 recent connections succeeded.'), findsOneWidget);

    await _pump(tester, const LogViewModel(available: true, copied: true));
    expect(find.text('Recent entries copied.'), findsOneWidget);
  });

  for (final width in [360.0, 1100.0]) {
    testWidgets('keyboard reaches actions in order at $width', (tester) async {
      await _pump(tester, _filled, width: width);
      for (var i = 0; i < 3; i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
      }
      expect(_calls, ['filter', 'copy', 'refresh']);
    });
  }

  testWidgets('entries and buttons have semantics', (tester) async {
    final handle = tester.ensureSemantics();
    await _pump(tester, _filled);
    expect(
      find.bySemanticsLabel('12:04:31\nOK\ndiscord.com connected'),
      findsOneWidget,
    );
    expect(
      tester.getSemantics(find.widgetWithText(FilledButton, 'Copy')),
      isSemantics(label: 'Copy', isButton: true, isEnabled: true),
    );
    handle.dispose();
  });
}
