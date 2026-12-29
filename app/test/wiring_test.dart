import 'dart:async';

import 'package:fixnum/fixnum.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/engine/client.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart' hide LogView;
import 'package:vasleshkon/engine/generated/v1.pb.dart' as pb show LogView;
import 'package:vasleshkon/main.dart';

/// Holds each command until the test answers it.
class _Engine implements EngineClient {
  final sent = <Command>[];
  final _waiting = <(Command, Completer<Reply>)>[];
  final _events = StreamController<Event>.broadcast();

  @override
  Future<Reply> send(Command command) {
    sent.add(command);
    final reply = Completer<Reply>();
    _waiting.add((command, reply));
    return reply.future;
  }

  @override
  Stream<Event> get events => _events.stream;

  @override
  Future<void> close() => _events.close();

  List<Command> of(Command_Action action) => [
    for (final c in sent)
      if (c.whichAction() == action) c,
  ];

  /// Answers the oldest (or [newest]) waiting command of this kind.
  void answer(Command_Action action, Reply reply, {bool newest = false}) {
    final matches = [
      for (final w in _waiting)
        if (w.$1.whichAction() == action) w,
    ];
    final found = newest ? matches.last : matches.first;
    _waiting.remove(found);
    found.$2.complete(reply);
  }
}

Snapshot _snapshot({
  Phase phase = Phase.PHASE_NOT_INSTALLED,
  SetupAction setup = SetupAction.SETUP_ACTION_INSTALL,
  String mode = '',
  bool tray = true,
  List<Service> services = const [],
  bool unfinished = false,
  String active = '',
  int seq = 1,
}) => Snapshot(
  epoch: 'w1',
  seq: Int64(seq),
  revision: Int64(seq),
  phase: phase,
  services: services,
  applied: mode.isEmpty
      ? Settings()
      : Settings(mode: mode, dns: 'auto', bridge: true, tray: tray),
  actions: AvailableActions(setup: setup),
  setupUnfinished: unfinished,
  activeOperation: active,
  latestEvent: '12:04  Ready',
);

final _catalog = Catalog(
  services: [
    Service.SERVICE_DISCORD,
    Service.SERVICE_ROBLOX,
    Service.SERVICE_WATTPAD,
  ],
  modes: ['auto', 'split2', 'brandnew'],
  dns: ['auto', 'google'],
  version: '3.0.0',
  defaults: Draft(
    services: [Service.SERVICE_DISCORD, Service.SERVICE_ROBLOX],
    mode: 'auto',
    dns: 'auto',
    bridge: true,
    tray: true,
  ),
);

Reply _draft(
  SetupAction setup, {
  ErrorCode problem = ErrorCode.ERROR_CODE_UNSPECIFIED,
  List<String> changed = const [],
}) => Reply(
  draft: DraftState(setup: setup, problem: problem, changed: changed),
);

Reply _failure(ErrorCode code) => Reply(failure: Failure(code: code));

const _status = Command_Action.refreshStatus;
const _evaluate = Command_Action.evaluateDraft;
const _read = Command_Action.readLog;
const _report = Command_Action.getReport;

String? _copied;

/// Starts the app and answers its first reads.
Future<_Engine> _launch(
  WidgetTester tester, {
  Snapshot? snapshot,
  Reply? catalog,
  String release = '',
  double width = 1100,
}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = Size(width, 900);
  addTearDown(tester.view.reset);
  _copied = null;
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
    SystemChannels.platform,
    (call) async {
      if (call.method == 'Clipboard.setData') {
        _copied = (call.arguments as Map)['text'] as String;
      }
      return null;
    },
  );
  final engine = _Engine();
  await tester.pumpWidget(MainApp(key: UniqueKey(), client: engine));
  engine.answer(_status, Reply(snapshot: snapshot ?? _snapshot()));
  engine.answer(Command_Action.checkUpdate, Reply(newerRelease: release));
  engine.answer(Command_Action.getCatalog, catalog ?? Reply(catalog: _catalog));
  await tester.pump();
  return engine;
}

Future<void> _go(WidgetTester tester, String destination) async {
  if (destination == 'Status') {
    if (find.byTooltip('Back to home').evaluate().isEmpty) {
      await tester.tap(find.byKey(const ValueKey('advanced')));
      await tester.pump();
    }
    await tester.tap(find.byTooltip('Back to home'));
  } else {
    if (find.byKey(const ValueKey('advanced')).evaluate().isNotEmpty) {
      await tester.tap(find.byKey(const ValueKey('advanced')));
      await tester.pump();
      if (destination == 'Settings') return;
    }
    await tester.tap(find.byTooltip(destination));
  }
  await tester.pump();
}

Future<void> _press(WidgetTester tester, Finder finder) async {
  await tester.ensureVisible(finder);
  await tester.pump();
  await tester.tap(finder);
  await tester.pump();
}

bool _enabled(WidgetTester tester, String label) =>
    tester
        .widget<FilledButton>(find.widgetWithText(FilledButton, label))
        .onPressed !=
    null;

Reply _log(String text, [Severity severity = Severity.SEVERITY_INFO]) => Reply(
  log: pb.LogView(
    summary: 'Summary of $text',
    rows: [Line(severity: severity, time: '12:00:00', text: text)],
  ),
);

void main() {
  for (final width in [360.0, 1100.0]) {
    testWidgets('a late draft answer is ignored at $width', (tester) async {
      final engine = await _launch(tester, width: width);
      engine.answer(_evaluate, _draft(SetupAction.SETUP_ACTION_INSTALL));
      await tester.pump();

      await _go(tester, 'Details');
      await _press(tester, find.text('Wattpad'));
      await _press(tester, find.text('Wattpad'));
      final asked = engine.of(_evaluate);
      expect(asked.last.evaluateDraft.draft.services, hasLength(2));

      // The newer question is answered first, then the outdated one.
      engine.answer(
        _evaluate,
        _draft(SetupAction.SETUP_ACTION_INSTALL),
        newest: true,
      );
      engine.answer(
        _evaluate,
        _draft(
          SetupAction.SETUP_ACTION_REPAIR,
          problem: ErrorCode.ERROR_CODE_CONFIG_INVALID,
        ),
      );
      await tester.pump();
      expect(find.widgetWithText(FilledButton, 'Install'), findsOneWidget);
      expect(find.textContaining('could not be read'), findsNothing);
    });
  }

  testWidgets('no service is reported and nothing is applied', (tester) async {
    final engine = await _launch(tester);
    await _go(tester, 'Details');
    await _press(tester, find.text('Discord'));
    await _press(tester, find.text('Roblox'));
    engine.answer(
      _evaluate,
      _draft(
        SetupAction.SETUP_ACTION_INSTALL,
        problem: ErrorCode.ERROR_CODE_INVALID_SELECTION,
      ),
      newest: true,
    );
    await tester.pump();
    expect(find.text('Select at least one service.'), findsOneWidget);
    expect(_enabled(tester, 'Install'), isFalse);
    expect(find.textContaining('This version can only read.'), findsOneWidget);
    expect(engine.of(Command_Action.apply), isEmpty);
  });

  testWidgets('unsaved choices survive a new snapshot', (tester) async {
    Snapshot installed({String mode = 'auto', bool tray = true, int seq = 1}) =>
        _snapshot(
          phase: Phase.PHASE_RUNNING,
          setup: SetupAction.SETUP_ACTION_REPAIR,
          mode: mode,
          tray: tray,
          services: [Service.SERVICE_DISCORD],
          seq: seq,
        );
    final engine = await _launch(tester, snapshot: installed());
    await _go(tester, 'Settings');
    engine.answer(_status, Reply(snapshot: installed(seq: 2)));
    await _press(tester, find.text('Method'));
    await _press(tester, find.text('split2'));

    // Something else turns the tray off and saves another method.
    await _go(tester, 'Status');
    engine.answer(
      _status,
      Reply(snapshot: installed(mode: 'brandnew', tray: false, seq: 3)),
    );
    await tester.pump();
    final draft = engine.of(_evaluate).last.evaluateDraft.draft;
    expect(draft.mode, 'split2');
    expect(draft.tray, isFalse);
  });

  testWidgets('startup and connection can be switched independently', (
    tester,
  ) async {
    final engine = await _launch(tester);
    await _go(tester, 'Settings');
    Draft choices() => engine.of(_evaluate).last.evaluateDraft.draft;
    expect(choices().tray, isTrue);
    expect(choices().manualConnect, isFalse);
    await _press(tester, find.text('Auto connect'));
    expect(choices().manualConnect, isTrue);
    expect(choices().tray, isTrue);
    await _press(tester, find.text('Auto start'));
    expect(choices().tray, isFalse);
    expect(choices().manualConnect, isTrue);
    await _press(tester, find.text('Auto connect'));
    expect(choices().manualConnect, isFalse);
    expect(choices().tray, isFalse);
  });

  testWidgets('the draft decides the button text', (tester) async {
    final engine = await _launch(
      tester,
      snapshot: _snapshot(
        phase: Phase.PHASE_STOPPED,
        setup: SetupAction.SETUP_ACTION_REPAIR,
        mode: 'auto',
        services: [Service.SERVICE_DISCORD],
      ),
    );
    await _press(tester, find.byTooltip('Roblox'));
    engine.answer(
      _evaluate,
      _draft(SetupAction.SETUP_ACTION_APPLY, changed: ['services']),
      newest: true,
    );
    await tester.pump();
    expect(_enabled(tester, 'Apply changes'), isFalse);
  });

  testWidgets('a stale revision reads the state and asks again', (
    tester,
  ) async {
    final engine = await _launch(tester);
    engine.answer(_evaluate, _failure(ErrorCode.ERROR_CODE_STALE_REVISION));
    await tester.pump();
    expect(engine.of(_status), hasLength(2));

    engine.answer(_status, Reply(snapshot: _snapshot(seq: 2)));
    await tester.pump();
    expect(engine.of(_evaluate), hasLength(2));
  });

  testWidgets('an empty catalog offers nothing', (tester) async {
    final engine = await _launch(tester, catalog: Reply(catalog: Catalog()));
    await _go(tester, 'Settings');
    engine.answer(_status, Reply(snapshot: _snapshot()));
    await _press(tester, find.text('DNS'));
    expect(find.text('No choices are available.'), findsOneWidget);
  });

  testWidgets('an unsupported catalog is a failure', (tester) async {
    await _launch(tester, catalog: _failure(ErrorCode.ERROR_CODE_UNSUPPORTED));
    await _go(tester, 'Settings');
    expect(find.text('This version cannot do that yet.'), findsOneWidget);
    expect(find.text('All settings applied.'), findsNothing);
  });

  testWidgets('status shows the latest event and an unfinished setup', (
    tester,
  ) async {
    const unfinished =
        'The last setup did not finish. Click Repair to put everything in '
        'order.';
    final engine = await _launch(
      tester,
      snapshot: _snapshot(phase: Phase.PHASE_REPAIR_NEEDED, unfinished: true),
    );
    await _go(tester, 'Details');
    expect(find.text('12:04  Ready'), findsOneWidget);
    await _go(tester, 'Status');
    expect(find.text(unfinished), findsOneWidget);

    // A running operation wins over that headline.
    engine.answer(
      _status,
      Reply(
        snapshot: _snapshot(
          phase: Phase.PHASE_STARTING,
          unfinished: true,
          active: 'op1',
          seq: 2,
        ),
      ),
    );
    await tester.pump();
    expect(find.text('Starting'), findsOneWidget);
    expect(find.text(unfinished), findsNothing);
  });

  testWidgets('a newer release is named, and no answer shows nothing', (
    tester,
  ) async {
    await _launch(tester, release: 'v9.1');
    expect(find.text('Update available · v9.1'), findsOneWidget);

    await _launch(tester);
    expect(find.textContaining('Update available'), findsNothing);
    expect(find.textContaining('up to date'), findsNothing);
  });

  testWidgets('the log reads on opening, filters and copies', (tester) async {
    final engine = await _launch(tester);
    await _go(tester, 'Log');
    engine.answer(_read, _log('first', Severity.SEVERITY_GOOD));
    await tester.pump();
    expect(find.text('first'), findsOneWidget);
    expect(find.text('Summary of first'), findsOneWidget);

    await _press(tester, find.text('Show issues only'));
    expect(engine.of(_read).last.readLog.issuesOnly, isTrue);
    engine.answer(_read, _log('issue', Severity.SEVERITY_BAD));
    await tester.pump();
    expect(find.text('issue'), findsOneWidget);
    expect(find.text('first'), findsNothing);

    await _press(tester, find.text('Refresh'));
    expect(engine.of(_read), hasLength(3));
    engine.answer(_read, _log('issue'));
    await tester.pump();

    await _press(tester, find.text('Copy'));
    expect(engine.of(_report).last.getReport.kind, ReportKind.REPORT_KIND_LOG);
    engine.answer(_report, Reply(report: 'log entries'));
    await tester.pump();
    expect(_copied, 'log entries');
    expect(find.text('Recent entries copied.'), findsOneWidget);
  });

  testWidgets('the log follows while visible and keeps the place', (
    tester,
  ) async {
    Reply many(int count) => Reply(
      log: pb.LogView(
        summary: '$count entries',
        rows: [for (var i = 0; i < count; i++) Line(text: 'entry $i')],
      ),
    );
    const tick = Duration(seconds: 2);
    final engine = await _launch(tester);
    await _go(tester, 'Log');
    engine.answer(_read, many(60));
    await tester.pump();

    final list = tester
        .state<ScrollableState>(find.byType(Scrollable).last)
        .position;
    list.jumpTo(300);
    await tester.pump(tick);
    expect(engine.of(_read), hasLength(2));
    // A timed read shows no progress bar, which would shift the page.
    expect(find.byType(LinearProgressIndicator), findsNothing);
    engine.answer(_read, many(61));
    await tester.pump();
    await tester.pump();
    expect(list.pixels, 300);
    expect(find.text('61 entries'), findsOneWidget);

    // Someone at the end stays at the end.
    list.jumpTo(list.maxScrollExtent);
    await tester.pump(tick);
    engine.answer(_read, many(70));
    await tester.pump();
    await tester.pump();
    expect(list.pixels, list.maxScrollExtent);

    await _go(tester, 'Status');
    final reads = engine.of(_read).length;
    await tester.pump(const Duration(seconds: 10));
    expect(engine.of(_read), hasLength(reads));
  });

  testWidgets('the footer applies only changes and shows the version', (
    tester,
  ) async {
    final installed = _snapshot(
      phase: Phase.PHASE_RUNNING,
      setup: SetupAction.SETUP_ACTION_REPAIR,
      mode: 'auto',
      services: [Service.SERVICE_DISCORD],
    )..actions.canApply = true;
    final engine = await _launch(tester, snapshot: installed);
    await _go(tester, 'Settings');
    engine.answer(
      _status,
      Reply(snapshot: installed.deepCopy()..seq = Int64(2)),
    );
    await tester.pump();
    engine.answer(
      _evaluate,
      _draft(SetupAction.SETUP_ACTION_REPAIR),
      newest: true,
    );
    await tester.pump();
    expect(find.text('Version 3.0.0'), findsOneWidget);
    expect(find.text('All settings applied.'), findsOneWidget);
    expect(_enabled(tester, 'Apply'), isFalse);

    await _press(tester, find.text('Log issues only'));
    engine.answer(
      _evaluate,
      _draft(SetupAction.SETUP_ACTION_REPAIR, changed: ['problems_only_log']),
      newest: true,
    );
    await tester.pump();
    expect(find.text('You have unsaved changes.'), findsOneWidget);
    expect(_enabled(tester, 'Apply'), isTrue);
  });

  testWidgets('a late log answer does not replace a newer one', (tester) async {
    final engine = await _launch(tester);
    await _go(tester, 'Log');
    await _go(tester, 'Status');
    await _go(tester, 'Log');
    engine.answer(_read, _log('newer'), newest: true);
    engine.answer(_read, _log('older'));
    await tester.pump();
    expect(find.text('newer'), findsOneWidget);
    expect(find.text('older'), findsNothing);
  });

  testWidgets('a failed log read shows the failure and no entries', (
    tester,
  ) async {
    final engine = await _launch(tester);
    await _go(tester, 'Log');
    engine.answer(_read, _failure(ErrorCode.ERROR_CODE_UNSUPPORTED));
    await tester.pump();
    expect(find.text('This version cannot do that yet.'), findsOneWidget);
    expect(find.text('No entries yet.'), findsNothing);
  });

  testWidgets('both reports come from the engine', (tester) async {
    final engine = await _launch(tester);
    await _go(tester, 'Connection test');
    expect(_enabled(tester, 'Start test'), isTrue);

    await _press(tester, find.text('Copy report'));
    expect(
      engine.of(_report).last.getReport.kind,
      ReportKind.REPORT_KIND_CONNECTION,
    );
    engine.answer(_report, Reply(report: 'connection report'));
    await tester.pump();
    expect(_copied, 'connection report');
    expect(find.text('Report copied.'), findsOneWidget);

    await _press(tester, find.text('Discord diagnostics'));
    expect(
      engine.of(_report).last.getReport.kind,
      ReportKind.REPORT_KIND_DISCORD,
    );
    engine.answer(_report, Reply(report: 'discord summary'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Copy summary'));
    await tester.pumpAndSettle();
    expect(_copied, 'discord summary');

    await _press(tester, find.text('Copy report'));
    engine.answer(_report, _failure(ErrorCode.ERROR_CODE_INTERNAL));
    await tester.pump();
    expect(find.textContaining('did not complete'), findsOneWidget);
    expect(find.text('Report copied.'), findsNothing);
  });

  testWidgets('a debug report waits for the state after a failure', (
    tester,
  ) async {
    final ready = _snapshot()..actions.canApply = true;
    final engine = await _launch(tester, snapshot: ready);
    engine.answer(_evaluate, _draft(SetupAction.SETUP_ACTION_INSTALL));
    await tester.pump();
    await _press(tester, find.widgetWithText(FilledButton, 'Install'));

    final accepted = Reply(accepted: Accepted(operationId: 'op1'));
    var seq = 1;
    Event event() =>
        Event(epoch: 'w1', seq: Int64(++seq), operationId: 'op1');
    engine.answer(Command_Action.apply, accepted);
    await tester.pump();
    engine._events.add(
      event()
        ..failed = Failure(code: ErrorCode.ERROR_CODE_WINDOWS_COMPONENT),
    );
    await tester.pump();
    await tester.pump(const Duration(seconds: 1));
    await _press(tester, find.text('Copy debug report'));
    await tester.pump(const Duration(seconds: 1));
    expect(engine.of(Command_Action.diagnose), isEmpty);

    engine.answer(_status, Reply(snapshot: ready.deepCopy()..seq = Int64(2)));
    await tester.pump();
    expect(engine.of(Command_Action.diagnose).single.diagnose.system, isTrue);
    engine.answer(Command_Action.diagnose, accepted);
    engine._events.add(event()..finished = Finished());
    await tester.pump();
    await tester.pump();
    expect(
      engine.of(_report).single.getReport.kind,
      ReportKind.REPORT_KIND_SYSTEM,
    );
    engine.answer(_report, Reply(report: 'masked report'));
    await tester.pump();
    expect(_copied, 'masked report');
    expect(find.text('Debug report copied.'), findsOneWidget);
  });

  testWidgets('maintenance stays off except restoring the draft', (
    tester,
  ) async {
    final engine = await _launch(tester);
    await _go(tester, 'Settings');
    engine.answer(_status, Reply(snapshot: _snapshot(seq: 2)));
    await _press(tester, find.text('DNS'));
    await _press(tester, find.text('Google'));
    expect(_enabled(tester, 'Use Cloudflare'), isFalse);
    await _press(tester, find.text('Maintenance'));
    for (final label in ['Clear', 'Uninstall', 'Install']) {
      expect(_enabled(tester, label), isFalse, reason: label);
    }
    await _press(tester, find.text('Restore'));
    expect(engine.of(_evaluate).last.evaluateDraft.draft.dns, 'auto');
    expect(engine.of(Command_Action.clearLog), isEmpty);
  });
}
