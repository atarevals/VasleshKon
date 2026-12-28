import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:flutter/gestures.dart';
import 'package:vasleshkon/features/status/view.dart';
import 'package:vasleshkon/ui/shell.dart';
import 'package:vasleshkon/ui/theme.dart';

const _all = {
  StatusService.discord,
  StatusService.roblox,
  StatusService.wattpad,
};
const _two = {StatusService.discord, StatusService.roblox};

typedef _Case = ({
  StatusViewModel model,
  String title,
  String sub,
  String power,
  bool powerOn,
  String setup,
  bool setupOn,
});

const _cases = <String, _Case>{
  'loading': (
    model: StatusViewModel(),
    title: 'Checking status',
    sub: 'This takes a few seconds.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: false,
  ),
  'not installed': (
    model: StatusViewModel(
      phase: StatusPhase.notInstalled,
      setup: SetupButton.install,
      canSelect: true,
      selected: _two,
    ),
    title: 'Not installed',
    sub: 'Install the Windows service to get started.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: true,
  ),
  'repair needed': (
    model: StatusViewModel(
      phase: StatusPhase.repairNeeded,
      setup: SetupButton.repair,
      canSelect: true,
      startup: StartupFact.needsRepair,
    ),
    title: 'Repair needed',
    sub: 'The Windows service or routing rules are missing. Click Repair.',
    power: 'Connect',
    powerOn: false,
    setup: 'Repair',
    setupOn: true,
  ),
  'stopped': (
    model: StatusViewModel(
      phase: StatusPhase.stopped,
      setup: SetupButton.repair,
      canStart: true,
      canSelect: true,
      selected: _two,
      applied: _two,
      mode: 'auto',
      dns: DnsRoute.localRule,
      startup: StartupFact.automatic,
      bridge: BridgeFact.stopped,
    ),
    title: 'Stopped',
    sub: 'Discord and Roblox unavailable. Click Connect to reconnect.',
    power: 'Connect',
    powerOn: true,
    setup: 'Repair',
    setupOn: true,
  ),
  'running': (
    model: StatusViewModel(
      phase: StatusPhase.running,
      setup: SetupButton.apply,
      canStop: true,
      canSelect: true,
      selected: _two,
      applied: _all,
      mode: 'auto',
      learnedMethod: 'disoobsni',
      dns: DnsRoute.systemCloudflare,
      startup: StartupFact.automatic,
      bridge: BridgeFact.on,
      latestEvent: '12:04  Connected to discord.com through a very long route',
    ),
    title: 'Running',
    sub: 'Discord, Roblox and Wattpad enabled. You can close this window.',
    power: 'Disconnect',
    powerOn: true,
    setup: 'Apply changes',
    setupOn: true,
  ),
  'starting': (
    model: StatusViewModel(phase: StatusPhase.starting),
    title: 'Starting',
    sub: 'This takes a few seconds.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: false,
  ),
  'stopping': (
    model: StatusViewModel(phase: StatusPhase.stopping),
    title: 'Stopping',
    sub: 'This takes a few seconds.',
    power: 'Disconnect',
    powerOn: false,
    setup: 'Install',
    setupOn: false,
  ),
  'unknown': (
    model: StatusViewModel(
      phase: StatusPhase.unknown,
      startup: StartupFact.unknown,
    ),
    title: 'Status unknown',
    sub: 'Some system details could not be read.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: false,
  ),
  'read error': (
    model: StatusViewModel(phase: StatusPhase.readError),
    title: 'Could not read status',
    sub:
        'Extract the whole VasleshKon ZIP into a new folder and start it from '
        'there. If that fails, check Protection history in Windows Security.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: false,
  ),
  'conflicts': (
    model: StatusViewModel(
      phase: StatusPhase.notInstalled,
      setup: SetupButton.install,
      conflicts: ['GoodbyeDPI', 'Zapret'],
    ),
    title: 'Not installed',
    sub: 'Install the Windows service to get started.',
    power: 'Connect',
    powerOn: false,
    setup: 'Install',
    setupOn: true,
  ),
  'port in use': (
    model: StatusViewModel(
      phase: StatusPhase.stopped,
      setup: SetupButton.repair,
      canStart: true,
      applied: _two,
      portOwner: 'nginx',
    ),
    title: 'Stopped',
    sub: 'Discord and Roblox unavailable. Click Connect to reconnect.',
    power: 'Connect',
    powerOn: true,
    setup: 'Repair',
    setupOn: true,
  ),
};

final _calls = <String>[];

Future<void> _pump(
  WidgetTester tester,
  StatusViewModel model, {
  double width = 1100,
  double scale = 1,
  bool details = false,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = Size(width, 416);
  tester.platformDispatcher.textScaleFactorTestValue = scale;
  addTearDown(tester.view.reset);
  addTearDown(tester.platformDispatcher.clearTextScaleFactorTestValue);
  _calls.clear();
  await tester.pumpWidget(
    MaterialApp(
      theme: appTheme(),
      home: AppShell(
        pages: [
          StatusView(
            model: model,
            detailsOnly: details,
            onStart: () => _calls.add('start'),
            onStop: () => _calls.add('stop'),
            onSetup: () => _calls.add('setup'),
            onToggle: (service, on) => _calls.add('${service.name} $on'),
            onRetry: () => _calls.add('retry'),
            onCancel: () => _calls.add('cancel'),
            onDismiss: () => _calls.add('dismiss'),
            onUpdate: () => _calls.add('update'),
          ),
          for (var i = 1; i < 5; i++) const SizedBox(),
        ],
      ),
    ),
  );
}

bool _enabled(WidgetTester tester, String label) =>
    tester
        .widget<FilledButton>(find.widgetWithText(FilledButton, label))
        .onPressed !=
    null;

void main() {
  for (final MapEntry(key: name, value: c) in _cases.entries) {
    for (final width in [360.0, 664.0, 1100.0]) {
      for (final scale in [1.0, 2.0]) {
        testWidgets('$name at $width, text $scale', (tester) async {
          await _pump(tester, c.model, width: width, scale: scale);
          expect(find.byType(NavigationRail), findsNothing);
          expect(find.byType(NavigationBar), findsNothing);
          expect(
            find.byWidgetPredicate(
              (w) =>
                  w is Semantics &&
                  w.properties.label == 'Status: ${c.title}. ${c.sub}',
            ),
            findsOneWidget,
          );
          expect(find.byType(SwitchListTile), findsNothing);
          if (c.powerOn) {
            expect(find.text(c.power), findsNothing);
            expect(find.byTooltip(c.power), findsOneWidget);
            final power = tester.widget<Semantics>(
              find.byKey(const ValueKey('power')),
            );
            expect(power.properties.enabled, isTrue);
            expect(
              power.properties.toggled,
              c.model.phase == StatusPhase.running,
            );
          }
          if (c.model.phase == StatusPhase.notInstalled) {
            expect(find.byType(FilledButton), findsOneWidget);
            expect(
              find.textContaining('Maintenance → Uninstall'),
              findsOneWidget,
            );
            expect(find.byTooltip('Discord'), findsNothing);
          }
          if (c.model.phase == StatusPhase.stopped ||
              c.model.phase == StatusPhase.running) {
            for (final app in StatusService.values) {
              expect(find.byTooltip(app.title), findsOneWidget);
              expect(find.text(app.title), findsNothing);
            }
          }
          if (c.model.setup != SetupButton.none &&
                  c.model.setup != SetupButton.repair ||
              c.model.phase == StatusPhase.repairNeeded) {
            expect(_enabled(tester, c.setup), c.setupOn);
          }
        });
      }
    }
  }

  testWidgets(
    'power stays in place and the glyph changes only after confirmation',
    (tester) async {
      const off = StatusViewModel(
        phase: StatusPhase.stopped,
        applied: _two,
        selected: _two,
        canStart: true,
      );
      const waiting = StatusViewModel(
        phase: StatusPhase.starting,
        applied: _two,
        selected: _two,
        busy: true,
        canCancel: true,
      );
      const on = StatusViewModel(
        phase: StatusPhase.running,
        applied: _two,
        selected: _two,
        canStop: true,
      );
      final power = find.byKey(const ValueKey('power'));
      final icon = find.byIcon(Icons.power_settings_new_rounded);
      await _pump(tester, off, width: 664);
      final center = tester.getCenter(power);
      expect(icon, findsOneWidget);
      await _pump(tester, waiting, width: 664);
      expect(tester.getCenter(power), center);
      await tester.tap(power);
      await tester.pump(const Duration(milliseconds: 600));
      expect(_calls, isEmpty);
      expect(icon, findsOneWidget);
      expect(find.text('Connected'), findsNothing);
      await _pump(tester, on, width: 664);
      expect(tester.getCenter(power), center);
      await tester.pump(const Duration(milliseconds: 220));
      expect(icon, findsOneWidget);
      await tester.pump(const Duration(milliseconds: 300));
      expect(icon, findsNothing);
      await tester.tap(power);
      expect(_calls, ['stop']);
      await _pump(tester, off, width: 664);
      await tester.pump(const Duration(milliseconds: 510));
      expect(icon, findsOneWidget);
      await tester.tap(power);
      expect(_calls, ['start']);
    },
  );

  testWidgets('service icons, power and changes call the right actions', (
    tester,
  ) async {
    await _pump(tester, _cases['running']!.model, width: 664);
    await tester.tap(find.byTooltip('Disconnect'));
    await tester.tap(find.text('Apply changes'));
    await tester.tap(find.byTooltip('Wattpad'));
    expect(_calls, ['stop', 'setup', 'wattpad true']);
    await _pump(tester, _cases['stopped']!.model, width: 664);
    await tester.tap(find.byTooltip('Connect'));
    await tester.tap(find.byTooltip('Roblox'));
    expect(_calls, ['start', 'roblox false']);
  });

  testWidgets(
    'right click on the mark opens advanced settings and Escape goes home',
    (tester) async {
      await _pump(tester, _cases['not installed']!.model, width: 664);
      final mouse = await tester.createGesture(
        kind: PointerDeviceKind.mouse,
        buttons: kSecondaryMouseButton,
      );
      final mark = tester.getCenter(find.byKey(const ValueKey('brand')));
      await mouse.addPointer(location: mark);
      await mouse.down(mark);
      await mouse.up();
      await tester.pumpAndSettle();
      await tester.tap(find.text('Advanced settings'));
      await tester.pumpAndSettle();
      expect(find.text('Connection test'), findsOneWidget);
      expect(find.text('Settings'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.text('Install'), findsOneWidget);
      await mouse.removePointer();
    },
  );

  testWidgets('details retain facts, selection and repair', (tester) async {
    await _pump(tester, _cases['running']!.model, details: true);
    expect(find.byType(SwitchListTile), findsNWidgets(3));
    for (final value in [
      'Automatic (disoobsni)',
      'Cloudflare 1.1.1.1 (system)',
      'Starts automatically',
      'On',
    ]) {
      expect(find.text(value), findsOneWidget);
    }
    await _pump(tester, _cases['stopped']!.model, details: true);
    expect(_enabled(tester, 'Repair'), isTrue);
    expect(find.text('No entries yet'), findsOneWidget);
  });

  testWidgets('hover gives feedback without selecting or starting', (
    tester,
  ) async {
    await _pump(tester, _cases['stopped']!.model, width: 664);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer();
    final app = find.byTooltip('Wattpad');
    final button = find.byTooltip('Connect');
    for (final target in [app, button]) {
      await mouse.moveTo(tester.getCenter(target));
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 450));
    }
    await mouse.removePointer();
    expect(_calls, isEmpty);
    final handle = tester.ensureSemantics();
    expect(
      tester.getSemantics(find.byKey(const ValueKey(StatusService.discord))),
      isSemantics(
        label: 'Discord',
        isButton: true,
        hasToggledState: true,
        isToggled: true,
        isEnabled: true,
      ),
    );
    handle.dispose();
  });

  testWidgets('window controls use the runner and leave the page alone', (
    tester,
  ) async {
    const channel = MethodChannel('vasleshkon/window');
    final messenger = tester.binding.defaultBinaryMessenger;
    final actions = <String>[];
    messenger.setMockMethodCallHandler(channel, (call) async {
      actions.add(call.method);
      return null;
    });
    addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
    await _pump(tester, _cases['stopped']!.model, width: 664);
    final title = find.byKey(const ValueKey('window-drag'));
    await tester.drag(
      title,
      const Offset(80, 10),
      kind: PointerDeviceKind.mouse,
    );
    await tester.pump(const Duration(milliseconds: 350));
    await tester.tap(title);
    await tester.pump(const Duration(milliseconds: 90));
    await tester.tap(title);
    await tester.tap(find.byTooltip('Minimize'));
    await tester.tap(find.byTooltip('Close'));
    await tester.pumpAndSettle();
    expect(actions, ['drag', 'maximizeOrRestore', 'minimize', 'close']);
    expect(_calls, isEmpty);
  });

  testWidgets('mouse cursor stays stable on moving edges and resets on exit', (
    tester,
  ) async {
    await _pump(tester, _cases['stopped']!.model, width: 664);
    final mouse = TestGesture(
      dispatcher: tester.sendEventToBinding,
      kind: PointerDeviceKind.mouse,
      device: 9,
    );
    final tracker = tester.binding.mouseTracker;
    await mouse.addPointer();
    await mouse.moveTo(
      tester.getCenter(find.byKey(const ValueKey('window-drag'))),
    );
    expect(tracker.debugDeviceActiveCursor(9), SystemMouseCursors.grab);
    for (final target in [
      find.byKey(const ValueKey('brand')),
      find.byKey(const ValueKey('advanced')),
      find.byTooltip('Minimize'),
      find.byTooltip('Close'),
      find.byTooltip('Wattpad'),
      find.byKey(const ValueKey('power')),
    ]) {
      final edge = tester.getRect(target).bottomCenter;
      for (final inside in [true, false, true, false]) {
        await mouse.moveTo(edge + Offset(0, inside ? -1 : 1));
        for (var frame = 0; frame < 16; frame++) {
          await tester.pump(const Duration(milliseconds: 16));
          expect(
            tracker.debugDeviceActiveCursor(9),
            inside ? SystemMouseCursors.click : SystemMouseCursors.basic,
            reason: '$target, inside=$inside, frame=$frame',
          );
        }
      }
    }
    await mouse.removePointer();
    expect(_calls, isEmpty);
  });

  testWidgets('keyboard can reach each app and connect', (tester) async {
    await _pump(tester, _cases['stopped']!.model, width: 664);
    for (var i = 0; i < 12 && _calls.length < 4; i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      final focus = FocusManager.instance.primaryFocus?.context;
      if (focus?.findAncestorWidgetOfExactType<StatusView>() != null) {
        await tester.sendKeyEvent(LogicalKeyboardKey.enter);
        await tester.pump();
      }
    }
    expect(
      _calls,
      containsAll(['discord false', 'roblox false', 'wattpad true', 'start']),
    );
  });
}
