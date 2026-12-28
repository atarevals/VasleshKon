import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/features/settings/view.dart';
import 'package:vasleshkon/features/status/view.dart';
import 'package:vasleshkon/ui/theme.dart';

final _filled = SettingsViewModel(
  available: true,
  dnsChoices: dnsIds,
  methods: methodIds,
  setup: SetupButton.apply,
  canSystemDns: true,
  canClearLog: true,
  canRestore: true,
  on: {SettingsSwitch.bridge, SettingsSwitch.tray},
  dns: 'auto',
  method: 'auto',
  systemDnsCloudflare: false,
  hint: SettingsHint.unsaved,
  canApply: true,
  canFixDiscord: true,
  canUninstall: true,
  version: 'Version 3.0.0',
);

final _states = <String, SettingsViewModel>{
  'empty': const SettingsViewModel(),
  'filled': _filled,
  'busy': SettingsViewModel(
    available: true,
    busy: true,
    dnsChoices: dnsIds,
    methods: methodIds,
    canClearLog: true,
    canRestore: true,
    dns: 'quad9',
    method: 'frag',
    systemDnsCloudflare: true,
    hint: SettingsHint.applied,
    canApply: true,
    canFixDiscord: true,
    canUninstall: true,
  ),
  'error': const SettingsViewModel(
    available: true,
    canClearLog: true,
    error: 'The settings could not be saved.',
    hint: SettingsHint.notInstalled,
  ),
};

final _calls = <String>[];

Future<void> _pump(
  WidgetTester tester,
  SettingsViewModel model, {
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
        body: SettingsView(
          key: UniqueKey(),
          model: model,
          onSwitch: (setting, on) => _calls.add('${setting.name} $on'),
          onDns: (key) => _calls.add('dns $key'),
          onMethod: (key) => _calls.add('method $key'),
          onAction: (action) => _calls.add(action.name),
        ),
      ),
    ),
  );
}

Future<void> _open(WidgetTester tester, String tab) async {
  await tester.tap(find.widgetWithText(ChoiceChip, tab));
  await tester.pump();
}

Future<void> _press(WidgetTester tester, Finder finder) async {
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await tester.pump();
}

Iterable<String> _enabledButtons(WidgetTester tester) => [
  for (final button in tester.widgetList<FilledButton>(
    find.byType(FilledButton),
  ))
    if (button.onPressed != null) (button.child! as Text).data!,
];

void main() {
  for (final MapEntry(key: name, value: model) in _states.entries) {
    for (final width in [360.0, 1100.0]) {
      for (final scale in [1.0, 2.0]) {
        testWidgets('$name at $width, text $scale', (tester) async {
          // A layout overflow fails the test by itself.
          await _pump(tester, model, width: width, scale: scale);
          final enabled = model.available && !model.busy;
          expect(
            find.text('Not available yet'),
            model.available ? findsNothing : findsOneWidget,
          );
          expect(find.text(model.hint.text), findsWidgets);
          expect(
            find.byType(LinearProgressIndicator),
            model.busy ? findsOneWidget : findsNothing,
          );
          if (model.error.isNotEmpty) {
            expect(find.text(model.error), findsOneWidget);
          }

          final switches = tester.widgetList<SwitchListTile>(
            find.byType(SwitchListTile, skipOffstage: false),
          );
          expect(
            switches.map((s) => s.onChanged != null),
            everyElement(enabled),
          );
          expect(
            _enabledButtons(tester),
            model == _filled ? ['Apply'] : isEmpty,
          );

          for (final (tab, count) in [
            ('DNS', model.dnsChoices.length),
            ('Method', model.methods.length),
          ]) {
            await _open(tester, tab);
            final radios = tester.widgetList<RadioListTile<String>>(
              find.byType(RadioListTile<String>, skipOffstage: false),
            );
            expect(radios, hasLength(count), reason: tab);
            expect(radios.map((r) => r.enabled), everyElement(enabled));
          }

          await _open(tester, 'Maintenance');
          expect(_enabledButtons(tester), [
            if (enabled && model.canFixDiscord) 'Repair',
            if (enabled && model.canClearLog) 'Clear',
            if (enabled && model.canRestore) 'Restore',
            if (enabled && model.canUninstall) 'Uninstall',
            if (enabled && model.canApply) 'Apply',
          ]);
        });
      }
    }
  }

  testWidgets('the id lists are what the radios offer', (tester) async {
    await _pump(tester, _filled);
    for (final (tab, ids) in [('DNS', dnsIds), ('Method', methodIds)]) {
      await _open(tester, tab);
      expect([
        for (final radio in tester.widgetList<RadioListTile<String>>(
          find.byType(RadioListTile<String>, skipOffstage: false),
        ))
          radio.value,
      ], ids);
      expect(ids.toSet(), hasLength(ids.length));
    }
  });

  testWidgets('controls report to their callbacks', (tester) async {
    await _pump(tester, _filled);
    await _press(tester, find.text('Log issues only'));
    await _press(tester, find.text('Apply'));
    await _open(tester, 'DNS');
    await _press(tester, find.text('Google'));
    await _press(tester, find.text('Use Cloudflare'));
    await _open(tester, 'Method');
    await _press(tester, find.text('split2'));
    await _open(tester, 'Maintenance');
    await _press(tester, find.text('Uninstall'));
    expect(_calls, [
      'problemsOnlyLog true',
      'apply',
      'dns google',
      'systemDns',
      'method split2',
      'uninstall',
    ]);
    expect(find.text('Version 3.0.0'), findsOneWidget);
  });

  testWidgets('the footer button and notes follow the draft', (tester) async {
    for (final (setup, label) in [
      (SetupButton.install, 'Install'),
      (SetupButton.repair, 'Apply'),
      (SetupButton.apply, 'Apply'),
    ]) {
      await _pump(
        tester,
        SettingsViewModel(
          available: true,
          setup: setup,
          problem: 'Select at least one service.',
          hint: SettingsHint.unsaved,
          restartsDiscord: true,
          readOnly: true,
        ),
      );
      expect(find.widgetWithText(FilledButton, label), findsOneWidget);
      // A problem takes the place of the hint.
      expect(find.text('Select at least one service.'), findsOneWidget);
      expect(find.text('You have unsaved changes.'), findsNothing);
      expect(find.text('Applying this will restart Discord.'), findsOneWidget);
      expect(
        find.textContaining('This version can only read.'),
        findsOneWidget,
      );
    }
  });

  testWidgets('an empty catalog says so', (tester) async {
    await _pump(tester, const SettingsViewModel(available: true));
    for (final tab in ['DNS', 'Method']) {
      await _open(tester, tab);
      expect(find.text('No choices are available.'), findsOneWidget);
      expect(find.byType(RadioListTile<String>), findsNothing);
    }
  });

  testWidgets('system DNS says which way the button goes', (tester) async {
    await _pump(tester, _states['busy']!);
    await _open(tester, 'DNS');
    expect(find.text('On – Cloudflare DNS (1.1.1.1)'), findsOneWidget);
    expect(find.text('Use automatic DNS'), findsOneWidget);
  });

  for (final width in [360.0, 1100.0]) {
    testWidgets('keyboard order at $width', (tester) async {
      await _pump(tester, _filled, width: width);
      final seen = <String>[];
      for (var i = 0; i < 9; i++) {
        await tester.sendKeyEvent(LogicalKeyboardKey.tab);
        await tester.pump();
        seen.add(_focused());
      }
      expect(seen, [
        'General',
        'DNS',
        'Method',
        'Maintenance',
        'Discord update bridge',
        'Auto start',
        'Auto connect',
        'Log issues only',
        'Apply',
      ]);
    });
  }

  testWidgets('switches, tabs and actions have semantics', (tester) async {
    final handle = tester.ensureSemantics();
    await _pump(tester, _filled);
    expect(
      tester.getSemantics(find.widgetWithText(ChoiceChip, 'General')),
      isSemantics(label: 'General', isButton: true, isSelected: true),
    );
    expect(
      tester.getSemantics(find.byType(SwitchListTile).first),
      isSemantics(
        label: 'Discord update bridge\n${SettingsSwitch.bridge.description}',
        hasToggledState: true,
        isToggled: true,
      ),
    );
    await _open(tester, 'Maintenance');
    // The row name travels with its short button label.
    expect(
      tester.getSemantics(find.widgetWithText(FilledButton, 'Clear')),
      isSemantics(
        label:
            'Clear log\nDeletes your connection history and keeps your '
            'settings.\nClear',
        isButton: true,
        isEnabled: true,
      ),
    );
    handle.dispose();
  });
}

String _focused() {
  String? label;
  void visit(Element element) {
    if (label != null) return;
    if (element.widget case Text(:final data?)) {
      label = data;
    } else {
      element.visitChildren(visit);
    }
  }

  FocusManager.instance.primaryFocus!.context!.visitChildElements(visit);
  return label ?? '';
}
