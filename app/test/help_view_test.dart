import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/features/help/view.dart';
import 'package:vasleshkon/ui/theme.dart';

const _first = 'Discord is stuck on "Checking for updates"';

// Help is fixed text, so it has no busy state.
const _states = <String, HelpViewModel>{
  'unavailable': HelpViewModel(),
  'available': HelpViewModel(available: true),
  'error': HelpViewModel(
    available: true,
    error: 'The browser could not be opened.',
  ),
};

final _calls = <String>[];

Future<void> _pump(
  WidgetTester tester,
  HelpViewModel model, {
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
        body: HelpView(
          model: model,
          onRepository: () => _calls.add('repository'),
          onAsk: () => _calls.add('ask'),
        ),
      ),
    ),
  );
}

void main() {
  for (final MapEntry(key: name, value: model) in _states.entries) {
    for (final width in [360.0, 1100.0]) {
      for (final scale in [1.0, 2.0]) {
        testWidgets('$name at $width, text $scale', (tester) async {
          // A layout overflow fails the test by itself.
          await _pump(tester, model, width: width, scale: scale);
          final buttons = tester.widgetList<FilledButton>(
            find.byType(FilledButton),
          );
          expect(
            buttons.map((b) => b.onPressed != null),
            everyElement(model.available),
          );
          expect(find.byType(ExpansionTile), findsNWidgets(7));
          // Only the first answer starts open.
          expect(find.textContaining('If Status does not say'), findsOneWidget);
          expect(find.textContaining('Select Automatic'), findsNothing);
          expect(
            find.text('Not available yet'),
            model.available ? findsNothing : findsOneWidget,
          );
          if (model.error.isNotEmpty) {
            expect(find.text(model.error), findsOneWidget);
          }
        });
      }
    }
  }

  for (final width in [360.0, 1100.0]) {
    testWidgets('keyboard order and answers at $width', (tester) async {
      await _pump(tester, _states['available']!, width: width);
      Future<void> key(LogicalKeyboardKey key) async {
        await tester.sendKeyEvent(key);
        await tester.pumpAndSettle();
      }

      for (var i = 0; i < 2; i++) {
        await key(LogicalKeyboardKey.tab);
        await key(LogicalKeyboardKey.enter);
      }
      expect(_calls, ['repository', 'ask']);

      // Next come the questions: close the first, open the second.
      await key(LogicalKeyboardKey.tab);
      await key(LogicalKeyboardKey.enter);
      expect(find.textContaining('If Status does not say'), findsNothing);
      await key(LogicalKeyboardKey.tab);
      await key(LogicalKeyboardKey.enter);
      expect(find.textContaining('Select Automatic'), findsOneWidget);
    });
  }

  testWidgets('title, questions and links have semantics', (tester) async {
    final handle = tester.ensureSemantics();
    await _pump(tester, _states['available']!);
    expect(
      tester.getSemantics(find.text('What’s going wrong?')),
      isSemantics(label: 'What’s going wrong?', isHeader: true),
    );
    // Off Android the tile announces its state as a hint.
    expect(
      tester.getSemantics(find.text(_first)),
      isSemantics(hint: 'Expanded'),
    );
    expect(
      tester.getSemantics(find.text('I cannot connect on Vodafone')),
      isSemantics(hint: 'Collapsed'),
    );
    expect(
      tester.getSemantics(find.widgetWithText(FilledButton, 'View on GitHub')),
      isSemantics(label: 'View on GitHub', isButton: true, isEnabled: true),
    );
    handle.dispose();
  });
}
