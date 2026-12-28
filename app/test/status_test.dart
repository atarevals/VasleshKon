import 'dart:async';

import 'package:fixnum/fixnum.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/engine/client.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart';
import 'package:vasleshkon/main.dart';

class _FakeEngine implements EngineClient {
  final sent = <Command>[];
  final _waiting = <Completer<Reply>>[];
  var _events = StreamController<Event>.broadcast();
  var closed = false;

  @override
  Future<Reply> send(Command command) {
    // The other pages' reads are not under test here.
    if (!command.hasRefreshStatus() &&
        !command.hasStart() &&
        !command.hasStop()) {
      return Future.value(
        Reply(failure: Failure(code: ErrorCode.ERROR_CODE_UNSUPPORTED)),
      );
    }
    sent.add(command);
    _waiting.add(Completer());
    return _waiting.last.future;
  }

  @override
  Stream<Event> get events => _events.stream;

  @override
  Future<void> close() async => closed = true;

  /// Answers the oldest unanswered command.
  void answer(Reply reply) => _waiting.removeAt(0).complete(reply);

  void drop() =>
      _waiting.removeAt(0).completeError(const EngineException('pipe closed'));

  void emit(Event event) => _events.add(event);

  void breakEvents() => _events.addError(const EngineException('pipe closed'));

  void endEvents() {
    _events.close();
    _events = StreamController.broadcast();
  }

  List<Command> get refreshes => [
    for (final c in sent)
      if (c.hasRefreshStatus()) c,
  ];
  List<Command> get starts => [
    for (final c in sent)
      if (c.hasStart()) c,
  ];
}

Snapshot _snapshot(
  Phase phase, {
  int seq = 4,
  String epoch = 'w1',
  String active = '',
}) => Snapshot(
  epoch: epoch,
  seq: Int64(seq),
  revision: Int64(seq + 4),
  phase: phase,
  services: [Service.SERVICE_DISCORD],
  actions: AvailableActions(
    setup: SetupAction.SETUP_ACTION_REPAIR,
    canStart: phase == Phase.PHASE_STOPPED,
    canStop: phase == Phase.PHASE_RUNNING,
  ),
  activeOperation: active,
);

Reply _state(Phase phase, {int seq = 4, String epoch = 'w1'}) => Reply(
  snapshot: _snapshot(phase, seq: seq, epoch: epoch),
);

Reply _accepted() => Reply(accepted: Accepted(operationId: 'op9'));

Reply _failure(ErrorCode code) => Reply(failure: Failure(code: code));

Event _event(
  int seq, {
  String epoch = 'w1',
  Phase? progress,
  Phase? confirmed,
  ErrorCode? failed,
}) => Event(
  epoch: epoch,
  seq: Int64(seq),
  operationId: 'op9',
  progress: progress,
  confirmed: confirmed == null ? null : _snapshot(confirmed, seq: seq),
  failed: failed == null ? null : Failure(code: failed),
);

/// Checks the same running app at both layout widths.
Future<void> _shows(
  WidgetTester tester,
  String title, {
  String? enabled,
  String? notice,
}) async {
  for (final width in [360.0, 1100.0]) {
    tester.view.physicalSize = Size(width, 900);
    await tester.pump();

    expect(
      find.byWidgetPredicate(
        (w) =>
            w is Semantics &&
            (w.properties.label ?? '').startsWith('Status: $title.'),
      ),
      findsOneWidget,
      reason: '$title at $width',
    );
    final on = [
      for (final button in tester.widgetList<FilledButton>(
        find.byType(FilledButton),
      ))
        if (button.onPressed != null) (button.child! as Text).data,
      for (final power in tester.widgetList<Semantics>(
        find.byKey(const ValueKey('power')),
      ))
        if (power.properties.enabled == true) power.properties.label,
    ];
    expect(on, [?enabled], reason: 'enabled buttons at $width');
    if (notice != null) expect(find.text(notice), findsOneWidget);
  }
}

Future<_FakeEngine> _launch(WidgetTester tester, {Phase? phase}) async {
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1100, 900);
  addTearDown(tester.view.reset);
  final engine = _FakeEngine();
  await tester.pumpWidget(MainApp(client: engine));
  if (phase != null) {
    engine.answer(_state(phase));
    await tester.pump();
  }
  return engine;
}

Future<void> _tap(WidgetTester tester, String label) async {
  await tester.tap(
    label == 'Connect' || label == 'Disconnect'
        ? find.byTooltip(label)
        : find.widgetWithText(FilledButton, label),
  );
  await tester.pump();
}

void main() {
  testWidgets('delayed confirmation shows only progress until then', (
    tester,
  ) async {
    final engine = await _launch(tester);
    await _shows(tester, 'Checking status');
    engine.answer(_state(Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped', enabled: 'Connect');

    await _tap(tester, 'Connect');
    expect(engine.sent.last.expectedRevision, Int64(8));
    await _shows(tester, 'Stopped');
    await tester.tap(find.byKey(const ValueKey('power')));
    expect(engine.starts, hasLength(1));

    engine.answer(_accepted());
    await _shows(tester, 'Starting', enabled: 'Cancel');
    // Progress is not confirmation, and nothing polls while waiting.
    engine.emit(_event(5, progress: Phase.PHASE_RUNNING));
    await tester.pump(const Duration(minutes: 1));
    await _shows(tester, 'Starting', enabled: 'Cancel');
    expect(engine.sent, hasLength(2));

    engine.emit(_event(6, confirmed: Phase.PHASE_RUNNING));
    await _shows(tester, 'Running', enabled: 'Disconnect');
  });

  testWidgets('a confirmation that overtakes Accepted still finishes', (
    tester,
  ) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.emit(_event(5, confirmed: Phase.PHASE_RUNNING));
    await tester.pump();
    engine.answer(_accepted());
    await _shows(tester, 'Running', enabled: 'Disconnect');
  });

  testWidgets('finished ends the operation without claiming a change', (
    tester,
  ) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.answer(_accepted());
    await tester.pump();

    engine.emit(
      Event(epoch: 'w1', seq: Int64(5), operationId: 'op9', line: Line()),
    );
    await _shows(tester, 'Starting', enabled: 'Cancel');
    engine.emit(
      Event(
        epoch: 'w1',
        seq: Int64(6),
        operationId: 'op9',
        finished: Finished(),
      ),
    );
    await _shows(tester, 'Stopped', enabled: 'Connect');
    expect(engine.sent, hasLength(2));
  });

  testWidgets('failure after Accepted never shows success', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.answer(_accepted());
    await tester.pump();

    engine.emit(_event(5, failed: ErrorCode.ERROR_CODE_PORT_BUSY));
    await _shows(tester, 'Last known: Stopped');
    engine.answer(_state(Phase.PHASE_STOPPED, seq: 5));
    await _shows(
      tester,
      'Stopped',
      enabled: 'Connect',
      notice: 'Another program is using port 443. VasleshKon needs this port.',
    );
  });

  testWidgets('duplicate, old and foreign events change nothing', (
    tester,
  ) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    engine.emit(_event(5, confirmed: Phase.PHASE_RUNNING));
    await tester.pump();

    engine.emit(_event(5, confirmed: Phase.PHASE_STOPPED));
    engine.emit(_event(3, confirmed: Phase.PHASE_STOPPED));
    await _shows(tester, 'Running', enabled: 'Disconnect');
    expect(engine.sent, hasLength(1));

    // Another epoch is a restarted engine, so only a snapshot counts.
    engine.emit(_event(6, epoch: 'w2', confirmed: Phase.PHASE_STOPPED));
    await _shows(tester, 'Last known: Running');
    engine.answer(_state(Phase.PHASE_STOPPED, seq: 1, epoch: 'w2'));
    await _shows(tester, 'Stopped', enabled: 'Connect');
  });

  testWidgets('a stale revision keeps the old state marked', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.answer(_failure(ErrorCode.ERROR_CODE_STALE_REVISION));
    await _shows(tester, 'Last known: Stopped');

    engine.answer(_state(Phase.PHASE_STOPPED, seq: 7));
    await _shows(
      tester,
      'Stopped',
      enabled: 'Connect',
      notice:
          'The status changed before your request. '
          'Check it and try again.',
    );
    await _tap(tester, 'Connect');
    expect(engine.starts.last.id, isNot(engine.starts.first.id));
    expect(engine.starts.last.expectedRevision, Int64(11));
  });

  testWidgets('a missed event forces a fresh snapshot', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    engine.emit(_event(6, confirmed: Phase.PHASE_RUNNING));
    await _shows(tester, 'Last known: Stopped');
    expect(engine.refreshes, hasLength(2));

    // The snapshot is already older than an event seen while waiting.
    engine.emit(_event(7, confirmed: Phase.PHASE_STOPPED));
    await tester.pump();
    engine.answer(_state(Phase.PHASE_RUNNING, seq: 6));
    await _shows(tester, 'Last known: Stopped');

    await tester.pump(const Duration(milliseconds: 250));
    engine.answer(_state(Phase.PHASE_STOPPED, seq: 7));
    await _shows(tester, 'Stopped', enabled: 'Connect');
  });

  testWidgets('a failed first read reports it and tries again', (tester) async {
    final engine = await _launch(tester);
    engine.drop();
    await _shows(tester, 'Could not read status', enabled: 'Try again');
    expect(
      find.text(
        'Extract the whole VasleshKon ZIP into a new folder and start it from '
        'there. If that fails, check Protection history in Windows Security.',
      ),
      findsOneWidget,
    );
    await tester.pump(const Duration(milliseconds: 250));
    const message = 'The VasleshKon service is not responding.';
    engine.answer(
      Reply(
        failure: Failure(
          code: ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE,
          retryable: true,
        ),
      ),
    );
    await _shows(
      tester,
      'Could not read status',
      enabled: 'Try again',
      notice: message,
    );
    await tester.pump(const Duration(milliseconds: 500));
    engine.answer(_state(Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped', enabled: 'Connect');
    expect(find.text(message), findsNothing);
  });

  testWidgets('Try again is the way out of a final read failure', (
    tester,
  ) async {
    final engine = await _launch(tester);
    engine.answer(_failure(ErrorCode.ERROR_CODE_INCOMPATIBLE_VERSION));
    await tester.pump(const Duration(minutes: 1));
    await _shows(tester, 'Could not read status', enabled: 'Try again');
    expect(engine.sent, hasLength(1));

    await _tap(tester, 'Try again');
    // A second press while reading adds nothing.
    await _tap(tester, 'Try again');
    expect(engine.refreshes, hasLength(2));
    engine.answer(_state(Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped', enabled: 'Connect');
  });

  testWidgets('a snapshot asked for before a loss is not trusted', (
    tester,
  ) async {
    final engine = await _launch(tester);
    engine.breakEvents();
    await tester.pump();
    engine.answer(_state(Phase.PHASE_RUNNING));
    await _shows(tester, 'Could not read status', enabled: 'Try again');
    await tester.pump(const Duration(milliseconds: 250));
    engine.answer(_state(Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped', enabled: 'Connect');
  });

  testWidgets('reconnect backs off up to the cap', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_RUNNING);
    engine.breakEvents();
    await _shows(tester, 'Last known: Running');

    var tries = 1;
    for (final ms in [250, 500, 1000, 2000, 4000, 8000, 8000]) {
      await tester.pump(Duration(milliseconds: ms - 1));
      expect(engine.sent, hasLength(tries), reason: 'before $ms ms');
      await tester.pump(const Duration(milliseconds: 1));
      expect(engine.sent, hasLength(++tries), reason: 'after $ms ms');
      engine.drop();
      await tester.pump();
    }
    await tester.pump(const Duration(seconds: 8));
    engine.answer(_state(Phase.PHASE_RUNNING));
    await _shows(tester, 'Running', enabled: 'Disconnect');

    // A finished stream is replaced, and the new one is heard.
    engine.endEvents();
    await tester.pump(const Duration(milliseconds: 250));
    engine.answer(_state(Phase.PHASE_RUNNING));
    await tester.pump();
    engine.emit(_event(5, confirmed: Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped', enabled: 'Connect');
  });

  testWidgets('reconnect retries a command with the same id', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.drop();
    await _shows(tester, 'Last known: Stopped');

    await tester.pump(const Duration(milliseconds: 250));
    engine.answer(_state(Phase.PHASE_STOPPED));
    await _shows(tester, 'Stopped');
    expect(engine.starts, hasLength(2));
    expect(engine.starts.last, engine.starts.first);

    engine.answer(_accepted());
    await _shows(tester, 'Starting', enabled: 'Cancel');
    // Lost events: the snapshot says whether the operation is still active.
    engine.breakEvents();
    await tester.pump(const Duration(seconds: 1));
    engine.answer(
      Reply(snapshot: _snapshot(Phase.PHASE_STOPPED, active: 'op9')),
    );
    await _shows(tester, 'Starting', enabled: 'Cancel');
    engine.breakEvents();
    await tester.pump(const Duration(seconds: 2));
    engine.answer(_state(Phase.PHASE_RUNNING, seq: 9));
    await _shows(tester, 'Running', enabled: 'Disconnect');
  });

  testWidgets('a restarted engine never gets the old command', (tester) async {
    final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
    await _tap(tester, 'Connect');
    engine.drop();
    await tester.pump(const Duration(milliseconds: 250));
    engine.answer(_state(Phase.PHASE_STOPPED, seq: 1, epoch: 'w2'));
    await _shows(
      tester,
      'Stopped',
      enabled: 'Connect',
      notice:
          'The connection was lost before your request was confirmed. '
          'Check the status and try again.',
    );
    expect(engine.starts, hasLength(1));
  });

  for (final lost in [false, true]) {
    testWidgets('dispose during a request, then ${lost ? 'loss' : 'reply'}', (
      tester,
    ) async {
      final engine = await _launch(tester, phase: Phase.PHASE_STOPPED);
      await _tap(tester, 'Connect');
      await tester.pumpWidget(const SizedBox());
      expect(engine.closed, isTrue);

      lost ? engine.drop() : engine.answer(_accepted());
      // A pending retry timer would also fail the test.
      await tester.pump(const Duration(minutes: 1));
      expect(engine.sent, hasLength(2));
    });
  }
}
