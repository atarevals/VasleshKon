import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/main.dart';
import 'package:vasleshkon/ui/shell.dart';
import 'package:vasleshkon/ui/theme.dart';

void main() {
  testWidgets(
    'Switching themes preserves the page and adapts to a narrow window',
    (tester) async {
      tester.view.devicePixelRatio = 1;
      tester.view.physicalSize = const Size(980, 650);
      addTearDown(tester.view.reset);
      await tester.pumpWidget(const MainApp(advanced: true));
      final shell = tester.state<AppShellState>(find.byType(AppShell));
      ColorScheme palette() => Theme.of(shell.context).colorScheme;
      expect(palette().surface, bgColor);
      expect(palette().primary, accentColor);
      await tester.tap(find.text('Help'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Light mode'));
      await tester.pumpAndSettle();
      expect(palette().brightness, Brightness.light);
      expect(palette().primary, accentColor);
      expect(shell.page, AppPage.help);
      tester.view.physicalSize = const Size(360, 600);
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Dark mode'));
      await tester.pumpAndSettle();
      expect(palette().brightness, Brightness.dark);
      expect(shell.page, AppPage.help);
    },
  );
}
