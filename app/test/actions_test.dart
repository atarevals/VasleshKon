import 'dart:async';
import 'dart:io' show Directory, File;
import 'dart:ui' show AppExitResponse;

import 'package:fixnum/fixnum.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:vasleshkon/engine/client.dart';
import 'package:vasleshkon/engine/generated/v1.pb.dart';
import 'package:vasleshkon/features/diagnostics/controller.dart';
import 'package:vasleshkon/features/status/controller.dart';
import 'package:vasleshkon/main.dart';

/// Reads are answered at once. Changes wait for the test.
class _Engine implements EngineClient {
  _Engine(this.snapshot);

  Snapshot snapshot;
  final sent = <Command>[];
  final _waiting = <Completer<Reply>>[];
  final _events = StreamController<Event>.broadcast();
  var _seq = 1;
  final links = <Link>[];
  final reports = <ReportKind>[];
  var browserFails = false;
  var release = '';

  @override
  Future<Reply> send(Command command) {
    switch (command.whichAction()) {
      case Command_Action.refreshStatus:
        return Future.value(Reply(snapshot: snapshot));
      case Command_Action.getCatalog:
        return Future.value(Reply(catalog: _catalog));
      case Command_Action.evaluateDraft:
        final chosen = command.evaluateDraft.draft.mode;
        final saved = snapshot.applied.mode;
        return Future.value(
          Reply(
            draft: DraftState(
              setup: snapshot.actions.setup,
              changed: [if (saved.isNotEmpty && chosen != saved) 'mode'],
            ),
          ),
        );
      case Command_Action.checkUpdate:
        return Future.value(Reply(newerRelease: release));
      case Command_Action.openLink:
        links.add(command.openLink.link);
        return Future.value(
          browserFails
              ? Reply(failure: Failure(code: ErrorCode.ERROR_CODE_INTERNAL))
              : Reply(snapshot: snapshot),
        );
      case Command_Action.getReport:
        reports.add(command.getReport.kind);
        return Future.value(Reply(report: command.getReport.kind.name));
      case Command_Action.readLog:
        return Future.value(Reply(failure: Failure()));
      default:
        sent.add(command);
        _waiting.add(Completer());
        return _waiting.last.future;
    }
  }

  @override
  Stream<Event> get events => _events.stream;

  @override
  Future<void> close() => _events.close();

  List<Command> of(Command_Action action) => [
    for (final c in sent)
      if (c.whichAction() == action) c,
  ];

  void reply(Reply reply) => _waiting.removeAt(0).complete(reply);

  void accept() => reply(Reply(accepted: Accepted(operationId: 'op1')));

  void drop() =>
      _waiting.removeAt(0).completeError(const EngineException('pipe closed'));

  void emit({
    Phase? progress,
    Snapshot? confirmed,
    ErrorCode? failed,
    String detail = '',
    Line? line,
    Question? question,
    int? finished,
  }) => _events.add(
    Event(
      epoch: 'w1',
      seq: Int64(++_seq),
      operationId: 'op1',
      progress: progress,
      confirmed: confirmed,
      failed: failed == null ? null : Failure(code: failed, detail: detail),
      line: line,
      question: question,
      finished: finished == null ? null : Finished(code: finished),
    ),
  );

  /// Later reads include every event so far, as those of the real engine do.
  void catchUp() => snapshot = snapshot.deepCopy()..seq = Int64(_seq);

  void breakEvents() => _events.addError(const EngineException('pipe closed'));
}

final _catalog = Catalog(
  modes: ['auto', 'split2'],
  dns: ['auto'],
  defaults: Draft(
    services: [Service.SERVICE_DISCORD],
    mode: 'auto',
    dns: 'auto',
    bridge: true,
    tray: true,
  ),
);

Snapshot _state(
  Phase phase, {
  bool canApply = true,
  String active = '',
  String mode = '',
}) {
  final installed =
      phase == Phase.PHASE_RUNNING || phase == Phase.PHASE_STOPPED;
  return Snapshot(
    epoch: 'w1',
    seq: Int64.ONE,
    revision: Int64(7),
    phase: phase,
    services: installed ? [Service.SERVICE_DISCORD] : [],
    applied: mode.isEmpty
        ? Settings()
        : Settings(mode: mode, dns: 'auto', bridge: true, tray: true),
    activeOperation: active,
    actions: active.isNotEmpty
        ? AvailableActions()
        : AvailableActions(
            setup: installed
                ? SetupAction.SETUP_ACTION_REPAIR
                : SetupAction.SETUP_ACTION_INSTALL,
            canApply: canApply,
            canRemove: installed && canApply,
            canFixDiscord: installed && canApply,
          ),
  );
}

final _absent = _state(Phase.PHASE_NOT_INSTALLED);
final _running = _state(Phase.PHASE_RUNNING, mode: 'auto');

Future<_Engine> _launch(
  WidgetTester tester,
  Snapshot snapshot, {
  String release = '',
}) async {
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
    SystemChannels.platform,
    (call) async => null,
  );
  tester.view.devicePixelRatio = 1;
  tester.view.physicalSize = const Size(1100, 900);
  addTearDown(tester.view.reset);
  tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
    const MethodChannel('vasleshkon/window'),
    (call) async => null,
  );
  final engine = _Engine(snapshot)..release = release;
  await tester.pumpWidget(MainApp(key: UniqueKey(), client: engine));
  await tester.pump();
  return engine;
}

/// Lets a dialog or a new page settle without waiting on progress bars.
Future<void> _settle(WidgetTester tester) async {
  for (var i = 0; i < 4; i++) {
    await tester.pump(const Duration(milliseconds: 200));
  }
}

Future<void> _tap(WidgetTester tester, String label) async {
  if (['Settings', 'Help', 'Connection test'].contains(label) &&
      find.byKey(const ValueKey('advanced')).evaluate().isNotEmpty) {
    await tester.tap(find.byKey(const ValueKey('advanced')));
    await _settle(tester);
    if (label == 'Settings') return;
  }
  final target = label == 'Update available'
      ? find.textContaining(label)
      : find.text(label).last;
  await tester.ensureVisible(target);
  await tester.pump();
  await tester.tap(target);
  await _settle(tester);
}

bool _enabled(WidgetTester tester, String label) =>
    tester
        .widget<FilledButton>(find.widgetWithText(FilledButton, label))
        .onPressed !=
    null;

Finder get _dialog => find.byType(AlertDialog);

/// Opens a Settings tab and presses one of its buttons.
Future<void> _settings(WidgetTester tester, String tab, String button) async {
  await _tap(tester, 'Settings');
  await _tap(tester, tab);
  await _tap(tester, button);
}

/// Starts an install and lets the engine accept it.
Future<_Engine> _installing(WidgetTester tester) async {
  final engine = await _launch(tester, _absent);
  await _tap(tester, 'Install');
  engine.accept();
  await tester.pump();
  return engine;
}

Question _question(QuestionKind kind, [String id = 'q1']) =>
    Question(id: id, kind: kind, names: ['GoodbyeDPI', 'Zapret']);

void main() {
  testWidgets('a portable copy connects and removes everything again', (
    tester,
  ) async {
    final idle = _state(Phase.PHASE_NOT_INSTALLED)..portable = true;
    final running = _state(Phase.PHASE_RUNNING, mode: 'auto')..portable = true;
    running.actions.canStop = true;
    final engine = await _launch(tester, idle);
    expect(find.text('Install'), findsNothing);

    await tester.tap(find.byKey(const ValueKey('power')));
    await tester.pump();
    final draft = engine.sent.single.apply.draft;
    expect(draft.services, [Service.SERVICE_DISCORD]);
    expect(draft.tray, isFalse, reason: 'no sign-in task');
    expect(draft.manualConnect, isFalse);
    engine.accept();
    engine.snapshot = running;
    engine.emit(confirmed: running);
    await _settle(tester);

    await _tap(tester, 'Settings');
    expect(find.text('Auto start'), findsNothing);
    expect(find.text('Auto connect'), findsNothing);
    await _tap(tester, 'Maintenance');
    expect(find.text('Uninstall'), findsNothing);
    await tester.binding.handlePopRoute();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await _settle(tester);

    await tester.tap(find.byKey(const ValueKey('power')));
    await tester.pump();
    expect(engine.of(Command_Action.remove), hasLength(1));
    expect(engine.of(Command_Action.stop), isEmpty);
  });

  testWidgets('nothing can change while can_apply is false', (tester) async {
    final engine = await _launch(
      tester,
      _state(Phase.PHASE_NOT_INSTALLED, canApply: false),
    );
    expect(_enabled(tester, 'Install'), isFalse);
    // A test changes nothing, so it stays available.
    await _tap(tester, 'Connection test');
    expect(_enabled(tester, 'Start test'), isTrue);
    expect(engine.sent, isEmpty);
  });

  testWidgets('install shows success only once confirmed', (tester) async {
    final engine = await _launch(tester, _absent);
    await tester.tap(find.widgetWithText(FilledButton, 'Install'));
    await tester.tap(find.widgetWithText(FilledButton, 'Install'));
    await tester.pump();
    expect(engine.sent, hasLength(1), reason: 'a double click is one command');
    final apply = engine.sent.single;
    expect(apply.expectedRevision, Int64(7));
    expect(apply.apply.draft.services, [Service.SERVICE_DISCORD]);

    engine.accept();
    await tester.pump();
    expect(find.text('Starting'), findsOneWidget);
    expect(find.text('Connected'), findsNothing);
    engine.emit(progress: Phase.PHASE_STARTING);
    engine.emit(
      line: Line(severity: Severity.SEVERITY_INFO, text: 'Copying files'),
    );
    await tester.pump();
    expect(find.text('Copying files'), findsOneWidget);
    expect(find.byType(LinearProgressIndicator), findsOneWidget);

    engine.snapshot = _running;
    engine.emit(confirmed: _running);
    await tester.pump();
    expect(find.text('Connected'), findsNothing);
    expect(
      tester
          .widget<Semantics>(find.byKey(const ValueKey('power')))
          .properties
          .toggled,
      isTrue,
    );
    expect(find.text('Cancel'), findsNothing);
    expect(find.text('Activity'), findsNothing);
    expect(find.text('Copying files'), findsNothing);
    await _tap(tester, 'Settings');
    await _tap(tester, 'Details');
    expect(find.text('Last operation'), findsOneWidget);
    await _tap(tester, 'Dismiss');
    expect(find.text('Copying files'), findsNothing);
  });

  testWidgets('the draft follows the installation after a confirmed apply', (
    tester,
  ) async {
    final engine = await _launch(tester, _running);
    await _settings(tester, 'Method', 'split2');
    await _tap(tester, 'Apply');
    expect(engine.sent.single.apply.draft.mode, 'split2');
    engine.accept();
    await tester.pump();

    // The engine saved something else than asked: that is what shows.
    engine.snapshot = _running;
    engine.emit(confirmed: _running);
    await tester.pump();
    await _tap(tester, 'Settings');
    expect(
      tester.widget<RadioGroup<String>>(find.byType(RadioGroup<String>)),
      isA<RadioGroup<String>>().having((g) => g.groupValue, 'value', 'auto'),
    );
  });

  testWidgets('failure after progress is never success', (tester) async {
    final engine = await _installing(tester);
    engine.emit(progress: Phase.PHASE_STARTING);
    engine.emit(failed: ErrorCode.ERROR_CODE_INTERNAL);
    await _settle(tester);
    expect(find.textContaining('Install a Windows service'), findsOneWidget);
    expect(find.textContaining('did not complete'), findsOneWidget);
    expect(_dialog, findsNothing);
    expect(find.text('Connected'), findsNothing);
  });

  for (final (kind, button, choice) in [
    (QuestionKind.QUESTION_KIND_CONFLICTS, 'Cancel', Choice.CHOICE_CANCEL),
    (
      QuestionKind.QUESTION_KIND_CONFLICTS,
      'Install anyway',
      Choice.CHOICE_KEEP,
    ),
    (
      QuestionKind.QUESTION_KIND_CONFLICTS,
      'Stop and install',
      Choice.CHOICE_STOP,
    ),
    (
      QuestionKind.QUESTION_KIND_PORT_PROGRAM,
      'Stop and install',
      Choice.CHOICE_STOP,
    ),
    (QuestionKind.QUESTION_KIND_PORT_SERVICE, 'Cancel', Choice.CHOICE_CANCEL),
  ]) {
    testWidgets('${kind.name} answered with $button', (tester) async {
      final engine = await _installing(tester);
      engine.emit(question: _question(kind));
      await _settle(tester);
      expect(find.textContaining('GoodbyeDPI, Zapret'), findsOneWidget);

      await tester.tap(
        find.descendant(of: _dialog, matching: find.text(button)),
      );
      await _settle(tester);
      final answer = engine.of(Command_Action.answer).single.answer;
      expect(answer.operationId, 'op1');
      expect(answer.questionId, 'q1');
      expect(answer.choice, choice);
      expect(_dialog, findsNothing);
    });
  }

  for (final key in [LogicalKeyboardKey.enter, LogicalKeyboardKey.escape]) {
    testWidgets('${key.keyLabel} on a question cancels', (tester) async {
      final engine = await _installing(tester);
      engine.emit(question: _question(QuestionKind.QUESTION_KIND_CONFLICTS));
      await _settle(tester);
      await tester.sendKeyEvent(key);
      await _settle(tester);
      expect(
        engine.of(Command_Action.answer).single.answer.choice,
        Choice.CHOICE_CANCEL,
      );
    });
  }

  testWidgets('a question that expires closes unanswered', (tester) async {
    final engine = await _installing(tester);
    engine.emit(question: _question(QuestionKind.QUESTION_KIND_PORT_SERVICE));
    await _settle(tester);
    engine.emit(failed: ErrorCode.ERROR_CODE_PORT_BUSY);
    await _settle(tester);
    expect(_dialog, findsNothing);
    expect(engine.of(Command_Action.answer), isEmpty);
  });

  testWidgets('a question that overtakes Accepted is still asked', (
    tester,
  ) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Install');
    engine.emit(question: _question(QuestionKind.QUESTION_KIND_CONFLICTS));
    await tester.pump();
    expect(_dialog, findsNothing);
    engine.accept();
    await _settle(tester);
    expect(_dialog, findsOneWidget);
  });

  testWidgets('cancel asks once and waits for the engine', (tester) async {
    final engine = await _installing(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Cancel'));
    await tester.pump();
    final cancel = engine.of(Command_Action.cancel).single;
    expect(cancel.cancel.operationId, 'op1');
    expect(find.text('Cancel'), findsNothing);
    expect(find.text('Starting'), findsOneWidget);

    engine.reply(Reply(accepted: Accepted(operationId: 'op1')));
    engine.emit(failed: ErrorCode.ERROR_CODE_CANCELLED);
    await _settle(tester);
    expect(find.textContaining('Install a Windows service'), findsOneWidget);
    expect(find.text('Connected'), findsNothing);
    // Cancelled is what the user asked for, so it is not shown as an error.
    expect(find.text('The operation was cancelled.'), findsOneWidget);
    expect(find.byIcon(Icons.warning_amber), findsNothing);
  });

  testWidgets('a cancelled test is not an error either', (tester) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Connection test');
    await _tap(tester, 'Start test');
    engine.accept();
    await tester.pump();
    engine.emit(failed: ErrorCode.ERROR_CODE_CANCELLED);
    await _settle(tester);
    expect(find.text('The operation was cancelled.'), findsOneWidget);
    expect(find.byIcon(Icons.warning_amber), findsNothing);
  });

  testWidgets('help and update links go through the engine', (tester) async {
    final engine = await _launch(tester, _absent, release: 'v9.1');
    await _tap(tester, 'Update available');
    await _tap(tester, 'Help');
    await _tap(tester, 'View on GitHub');
    await _tap(tester, 'Ask a question or report an issue');
    expect(engine.links, [
      Link.LINK_LATEST_RELEASE,
      Link.LINK_REPOSITORY,
      Link.LINK_QUESTION,
    ]);

    engine.browserFails = true;
    await _tap(tester, 'View on GitHub');
    expect(find.text('The browser could not be opened.'), findsOneWidget);
  });

  testWidgets('reporting an issue copies, asks, then opens', (tester) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Connection test');
    await _tap(tester, 'Start test');
    engine.accept();
    engine.emit(finished: 0);
    await _settle(tester);
    await _tap(tester, 'Report an issue');
    expect(find.text('Report copied'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await _settle(tester);
    expect(engine.links, isEmpty);

    await _tap(tester, 'Report an issue');
    await _tap(tester, 'Open GitHub');
    expect(engine.links, [Link.LINK_CONNECTION_ISSUE]);
  });

  for (final (code, title) in [
    (
      ErrorCode.ERROR_CODE_ROUTE_INCOMPLETE,
      'Could not write to the hosts file',
    ),
    (ErrorCode.ERROR_CODE_DNS_FAILED, 'Windows DNS configuration failed'),
    (
      ErrorCode.ERROR_CODE_WINDOWS_COMPONENT,
      'A Windows component is not available',
    ),
    (ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE, 'VasleshKon could not start'),
    (ErrorCode.ERROR_CODE_FILES_MISSING, 'Files are missing'),
    (
      ErrorCode.ERROR_CODE_PERMISSION_DENIED,
      'Administrator rights are needed',
    ),
    (ErrorCode.ERROR_CODE_SETUP_FAILED, 'Setup could not be completed'),
    (ErrorCode.ERROR_CODE_SETUP_UNFINISHED, 'Setup did not finish'),
    (ErrorCode.ERROR_CODE_UNSUPPORTED, 'Unsupported PC'),
    (ErrorCode.ERROR_CODE_PORT_BUSY, 'Port 443 is busy'),
  ]) {
    testWidgets('a failed install explains $title', (tester) async {
      final engine = await _installing(tester);
      for (final text in ['first problem', 'the last problem']) {
        engine.emit(
          line: Line(severity: Severity.SEVERITY_BAD, text: text),
        );
      }
      engine.emit(
        line: Line(severity: Severity.SEVERITY_INFO, text: 'undone'),
      );
      engine.emit(failed: code, detail: 'HRESULT 0x80041002');
      await _settle(tester);
      expect(find.text(title), findsOneWidget);
      expect(
        find.textContaining(RegExp('443|Windows Security|SHA-256')),
        code == ErrorCode.ERROR_CODE_PORT_BUSY ? findsWidgets : findsNothing,
      );
      // The user sees the reason, and only the last one.
      expect(
        find.descendant(
          of: _dialog,
          matching: find.textContaining('the last problem'),
        ),
        findsOneWidget,
      );
      expect(
        find.descendant(
          of: _dialog,
          matching: find.textContaining('first problem'),
        ),
        findsNothing,
      );
      expect(find.textContaining('did not complete'), findsNothing);

      expect(find.text('HRESULT 0x80041002'), findsNothing);
      await _tap(tester, 'Technical details');
      expect(find.text('HRESULT 0x80041002'), findsOneWidget);

      if (code == ErrorCode.ERROR_CODE_UNSUPPORTED) {
        expect(find.text('Try again'), findsNothing);
        await _tap(tester, 'Close');
        expect(engine.sent, hasLength(1));
      } else {
        await _tap(tester, 'Try again');
        expect(engine.of(Command_Action.apply), hasLength(2));
      }
    });
  }

  for (final (action, code, title) in [
    (
      Command_Action.start,
      ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE,
      'VasleshKon could not start',
    ),
    (
      Command_Action.start,
      ErrorCode.ERROR_CODE_PORT_BUSY,
      'Port 443 is busy',
    ),
    (
      Command_Action.stop,
      ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE,
      'VasleshKon could not stop',
    ),
  ]) {
    testWidgets('$title after ${action.name}', (tester) async {
      final start = action == Command_Action.start;
      final state = _state(
        start ? Phase.PHASE_STOPPED : Phase.PHASE_RUNNING,
        mode: 'auto',
      );
      state.actions
        ..canStart = start
        ..canStop = !start;
      final engine = await _launch(tester, state);
      await tester.tap(find.byKey(const ValueKey('power')));
      await tester.pump();
      engine.accept();
      engine.emit(failed: code);
      await _settle(tester);
      expect(find.text(title), findsOneWidget);
      await _tap(tester, 'Try again');
      expect(engine.of(action), hasLength(2));
    });
  }

  testWidgets('a start blocked by an unfinished setup is repaired', (
    tester,
  ) async {
    final state = _state(Phase.PHASE_STOPPED, mode: 'auto');
    state.actions.canStart = true;
    final engine = await _launch(tester, state);
    await tester.tap(find.byKey(const ValueKey('power')));
    await tester.pump();
    engine.accept();
    engine.emit(failed: ErrorCode.ERROR_CODE_SETUP_UNFINISHED);
    await _settle(tester);
    await _tap(tester, 'Try again');
    expect(engine.of(Command_Action.start), hasLength(1));
    expect(engine.of(Command_Action.apply), hasLength(1));
  });

  testWidgets('a port that stays busy after stopping its owner is explained', (
    tester,
  ) async {
    final engine = await _installing(tester);
    engine.emit(question: _question(QuestionKind.QUESTION_KIND_PORT_PROGRAM));
    await _settle(tester);
    await _tap(tester, 'Stop and install');
    engine.emit(failed: ErrorCode.ERROR_CODE_PORT_BUSY);
    await _settle(tester);
    expect(find.text('Port 443 is busy'), findsOneWidget);
    expect(find.text('Try again'), findsOneWidget);
  });

  for (final (button, reports) in [
    ('Run diagnostics', <ReportKind>[]),
    ('Copy debug report', [ReportKind.REPORT_KIND_SYSTEM]),
  ]) {
    testWidgets('$button from a failure checks Windows', (tester) async {
      final engine = await _installing(tester);
      engine.emit(failed: ErrorCode.ERROR_CODE_WINDOWS_COMPONENT);
      engine.catchUp();
      await _settle(tester);
      await _tap(tester, button);
      expect(_dialog, findsNothing);
      expect(engine.sent.last.diagnose.system, isTrue);
      expect(find.text('Checking...'), findsOneWidget);
      expect(engine.reports, isEmpty, reason: 'the check comes first');

      engine.accept();
      engine.emit(
        line: Line(severity: Severity.SEVERITY_BAD, text: 'WMI service: FAIL'),
      );
      engine.emit(finished: 6);
      await _settle(tester);
      expect(find.text('FAIL'), findsOneWidget);
      expect(engine.reports, reports);
      expect(
        find.text('Debug report copied.'),
        reports.isEmpty ? findsNothing : findsOneWidget,
      );
      expect(engine.of(Command_Action.apply), hasLength(1));
    });
  }

  testWidgets('closing a failure dialog retries nothing', (tester) async {
    final engine = await _installing(tester);
    engine.emit(failed: ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE);
    await _settle(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await _settle(tester);
    expect(_dialog, findsNothing);
    expect(engine.sent, hasLength(1));
  });

  testWidgets('a busy engine or a declined port gets no failure dialog', (
    tester,
  ) async {
    var engine = await _launch(tester, _absent);
    await _tap(tester, 'Install');
    engine.reply(
      Reply(
        failure: Failure(
          code: ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE,
          retryable: true,
        ),
      ),
    );
    await _settle(tester);
    expect(_dialog, findsNothing);

    engine = await _installing(tester);
    engine.emit(question: _question(QuestionKind.QUESTION_KIND_PORT_PROGRAM));
    await _settle(tester);
    await _tap(tester, 'Cancel');
    engine.emit(failed: ErrorCode.ERROR_CODE_PORT_BUSY);
    await _settle(tester);
    expect(_dialog, findsNothing);
  });

  testWidgets('a lost connection leaves the outcome unknown', (tester) async {
    final engine = await _installing(tester);
    engine.emit(question: _question(QuestionKind.QUESTION_KIND_CONFLICTS));
    await _settle(tester);
    engine.breakEvents();
    await tester.pump();
    // Paused actions look and are off.
    expect(find.byTooltip('Connect'), findsNothing);
    expect(find.text('Install'), findsNothing);
    await _settle(tester);
    expect(_dialog, findsNothing);
    expect(engine.of(Command_Action.answer), isEmpty);

    // The engine no longer runs the operation and nothing confirmed it.
    await tester.pump(const Duration(seconds: 1));
    await _settle(tester);
    expect(find.textContaining('lost before your request'), findsOneWidget);
    expect(find.text('Connected'), findsNothing);
  });

  testWidgets('a lost reply is retried with the same id', (tester) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Install');
    engine.drop();
    await tester.pump(const Duration(seconds: 1));
    expect(engine.sent, hasLength(2));
    expect(engine.sent.last, engine.sent.first);
  });

  testWidgets('remove asks first, and Cancel sends nothing', (tester) async {
    final engine = await _launch(tester, _running);
    await _settings(tester, 'Maintenance', 'Uninstall');
    expect(find.text('Uninstall VasleshKon?'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await _settle(tester);
    expect(engine.sent, isEmpty);

    await _tap(tester, 'Uninstall');
    await tester.tap(
      find.descendant(of: _dialog, matching: find.text('Uninstall')),
    );
    await _settle(tester);
    expect(engine.sent.single.hasRemove(), isTrue);
    // The work shows on the Status page.
    engine.accept();
    await tester.pump();
    expect(find.text('Stopping'), findsOneWidget);
  });

  for (final (button, confirm, action) in [
    ('Clear', 'Clear', Command_Action.clearLog),
    ('Repair', 'Repair', Command_Action.fixDiscord),
  ]) {
    testWidgets('$action asks first and reports a failure', (tester) async {
      final engine = await _launch(tester, _running);
      await _tap(tester, 'Settings');
      await _tap(tester, 'Maintenance');
      await tester.tap(find.widgetWithText(FilledButton, button).first);
      await _settle(tester);
      await tester.tap(
        find.descendant(of: _dialog, matching: find.text(confirm)),
      );
      await _settle(tester);
      expect(engine.sent.single.whichAction(), action);

      engine.reply(
        Reply(failure: Failure(code: ErrorCode.ERROR_CODE_UNSUPPORTED)),
      );
      await _settle(tester);
      expect(find.text('This version cannot do that yet.'), findsOneWidget);
    });
  }

  testWidgets('system DNS is set from Settings', (tester) async {
    final engine = await _launch(tester, _running);
    await _settings(tester, 'DNS', 'Use Cloudflare');
    expect(engine.sent.single.setSystemDns.cloudflare, isTrue);
    engine.accept();
    engine.emit(confirmed: _running);
    await _settle(tester);
    expect(find.text('Connected'), findsNothing);
    expect(
      tester
          .widget<Semantics>(find.byKey(const ValueKey('power')))
          .properties
          .toggled,
      isTrue,
    );
  });

  for (final code in [0, 6]) {
    testWidgets('a test run shows its lines and ends with $code', (
      tester,
    ) async {
      final engine = await _launch(tester, _absent);
      await _tap(tester, 'Connection test');
      await _tap(tester, 'Start test');
      expect(engine.sent.single.diagnose.services, [Service.SERVICE_DISCORD]);
      engine.accept();
      await tester.pump();
      expect(find.text('Testing...'), findsOneWidget);
      expect(find.text('Cancel'), findsOneWidget);

      engine.emit(
        line: Line(severity: Severity.SEVERITY_GOOD, text: 'splitsni works'),
      );
      await tester.pump();
      // Lines show as they arrive, before the end.
      expect(find.text('splitsni works'), findsOneWidget);
      engine.emit(
        line: Line(severity: Severity.SEVERITY_BAD, text: 'split2: no, 900 ms'),
      );
      engine.emit(finished: code);
      await _settle(tester);
      expect(find.text('Try again'), findsOneWidget);
      expect(find.textContaining('did not finish'), findsNothing);
      // Name left, result right, as the original split the line.
      expect(
        tester.getTopRight(find.text('no, 900 ms')).dx,
        greaterThan(tester.getTopRight(find.text('split2')).dx + 200),
      );

      await _tap(tester, 'Report an issue');
      expect(find.text('Report copied'), findsOneWidget);
    });
  }

  testWidgets('a test that could not run is a failure', (tester) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Connection test');
    await _tap(tester, 'Start test');
    engine.accept();
    engine.emit(finished: 1);
    await _settle(tester);
    expect(find.textContaining('did not finish'), findsOneWidget);
    await _tap(tester, 'Report an issue');
    expect(find.text('Run a test first'), findsOneWidget);
  });

  testWidgets('a test can be cancelled, also in a read-only build', (
    tester,
  ) async {
    final engine = await _launch(
      tester,
      _state(Phase.PHASE_NOT_INSTALLED, canApply: false),
    );
    await _tap(tester, 'Connection test');
    await _tap(tester, 'Start test');
    engine.accept();
    await tester.pump();
    await _tap(tester, 'Cancel');
    expect(engine.of(Command_Action.cancel), hasLength(1));
    engine.reply(Reply(accepted: Accepted(operationId: 'op1')));
    engine.emit(finished: 1);
    await _settle(tester);
    expect(find.text('The operation was cancelled.'), findsOneWidget);
    expect(find.byIcon(Icons.warning_amber), findsNothing);
    await _tap(tester, 'Report an issue');
    expect(find.text('Run a test first'), findsOneWidget);
    expect(engine.links, isEmpty);
  });

  testWidgets('the system check and the test keep their own results', (
    tester,
  ) async {
    final engine = await _launch(tester, _absent);
    await _tap(tester, 'Connection test');
    await _tap(tester, 'Check Windows');
    expect(engine.sent.single.diagnose.system, isTrue);
    engine.accept();
    await tester.pump();
    expect(find.text('Checking...'), findsOneWidget);
    expect(find.text('Cancel'), findsOneWidget);
    expect(_enabled(tester, 'Start test'), isFalse);
    engine.emit(
      line: Line(severity: Severity.SEVERITY_GOOD, text: 'WMI service: PASS'),
    );
    await tester.pump();
    expect(find.text('PASS'), findsOneWidget);
    engine.emit(finished: 0);
    await _settle(tester);
    expect(find.text('Check again'), findsOneWidget);

    // Reporting an issue still needs a connection test.
    await _tap(tester, 'Report an issue');
    expect(find.text('Run a test first'), findsOneWidget);
    await _tap(tester, 'OK');

    await _tap(tester, 'Start test');
    expect(engine.sent.last.diagnose.system, isFalse);
    engine.accept();
    engine.emit(
      line: Line(severity: Severity.SEVERITY_GOOD, text: 'splitsni works'),
    );
    engine.emit(finished: 0);
    await _settle(tester);
    expect(find.text('splitsni works'), findsOneWidget);
    expect(find.text('PASS'), findsOneWidget);

    // The finished check is reported as it is.
    await _tap(tester, 'Copy debug report');
    expect(engine.reports, [ReportKind.REPORT_KIND_SYSTEM]);
    expect(find.text('Debug report copied.'), findsOneWidget);
    expect(engine.sent, hasLength(2));
  });

  for (final cancelled in [true, false]) {
    testWidgets('a system check ${cancelled ? 'cancelled' : 'that failed'}', (
      tester,
    ) async {
      final engine = await _launch(tester, _absent);
      await _tap(tester, 'Connection test');
      await _tap(tester, 'Check Windows');
      engine.accept();
      await tester.pump();
      if (cancelled) {
        await _tap(tester, 'Cancel');
        expect(engine.of(Command_Action.cancel), hasLength(1));
        engine.reply(Reply(accepted: Accepted(operationId: 'op1')));
      }
      engine.emit(finished: 1);
      engine.catchUp();
      await _settle(tester);
      expect(
        find.text(
          cancelled
              ? 'The operation was cancelled.'
              : 'The operation did not finish successfully.',
        ),
        findsOneWidget,
      );
      expect(
        find.byIcon(Icons.warning_amber),
        cancelled ? findsNothing : findsOneWidget,
      );
      // Nothing was found out yet, so a report starts with another check.
      await _tap(tester, 'Copy debug report');
      expect(engine.of(Command_Action.diagnose), hasLength(2));
      expect(engine.reports, isEmpty);
    });
  }

  test('the debug report is saved as text and as JSON', () async {
    final home = Directory.systemTemp.createTempSync('vasleshkon');
    addTearDown(() => home.deleteSync(recursive: true));
    final engine = _Engine(_absent);
    final status = StatusController(engine)..connect();
    final diagnostics = DiagnosticsController(
      engine,
      status,
      environment: {'USERPROFILE': home.path, 'LOCALAPPDATA': home.path},
    );

    void expectSaved(String folder) {
      final files = {
        for (final file in Directory('${home.path}/$folder').listSync())
          file.path.split('.').last: file as File,
      };
      expect(files.keys, unorderedEquals(['txt', 'json']));
      expect(files['txt']!.readAsStringSync(), 'REPORT_KIND_SYSTEM');
      expect(files['json']!.readAsStringSync(), 'REPORT_KIND_SYSTEM_JSON');
      expect(
        diagnostics.model.check.hint,
        matches('$folder.VasleshKon-diagnostics-[0-9]{8}-[0-9]{6}.txt'),
      );
      // The path names the user.
      expect(diagnostics.model.check.hint, isNot(contains(home.path)));
      expect(diagnostics.model.check.error, isEmpty);
    }

    // The first export has nothing to report yet, so it checks first.
    final saving = diagnostics.exportReport();
    await pumpEventQueue();
    engine.accept();
    engine.emit(finished: 0);
    await saving;
    expectSaved('VasleshKon');

    Directory('${home.path}/Downloads').createSync();
    await diagnostics.exportReport();
    expectSaved('Downloads');
    expect(engine.of(Command_Action.diagnose), hasLength(1));

    final nowhere = DiagnosticsController(engine, status, environment: {});
    await nowhere.exportReport();
    expect(nowhere.model.check.error, 'The report could not be saved.');

    nowhere.dispose();
    diagnostics.dispose();
    status.dispose();
    await engine.close();
  });

  testWidgets('Exit waits for the stop and Hide never stops the service', (
    tester,
  ) async {
    final running = _state(Phase.PHASE_RUNNING, mode: 'auto');
    running.actions.canStop = true;
    final engine = await _launch(tester, running);
    final calls = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      const MethodChannel('vasleshkon/window'),
      (call) async {
        calls.add(call.method);
        return null;
      },
    );
    final hide = tester.binding.handleRequestAppExit();
    await _settle(tester);
    await _tap(tester, 'Hide');
    expect(await hide, AppExitResponse.cancel);
    expect(engine.sent, isEmpty);
    expect(calls, ['minimize']);
    final exit = tester.binding.handleRequestAppExit();
    await _settle(tester);
    await _tap(tester, 'Exit');
    expect(engine.of(Command_Action.stop), hasLength(1));
    expect(calls, ['minimize']);
    engine.accept();
    await tester.pump();
    engine.emit(confirmed: _state(Phase.PHASE_STOPPED, mode: 'auto'));
    await _settle(tester);
    expect(await exit, AppExitResponse.exit);
    expect(calls, ['minimize', 'exitTray']);
  });

  testWidgets('declining service elevation leaves the window open', (
    tester,
  ) async {
    final running = _state(Phase.PHASE_RUNNING, mode: 'auto');
    running.actions.canStop = true;
    final engine = await _launch(tester, running);
    final exit = tester.binding.handleRequestAppExit();
    await _settle(tester);
    await _tap(tester, 'Exit');
    engine.reply(Reply(failure: Failure(code: ErrorCode.ERROR_CODE_CANCELLED)));
    await _settle(tester);
    expect(await exit, AppExitResponse.cancel);
    expect(find.text('Could not confirm the service stopped'), findsOneWidget);
  });

  testWidgets('closing during an operation is refused', (tester) async {
    final engine = await _installing(tester);
    expect(await tester.binding.handleRequestAppExit(), AppExitResponse.cancel);
    await _settle(tester);
    expect(find.text('Still working'), findsOneWidget);
    await _tap(tester, 'OK');

    engine.emit(confirmed: _running);
    await _settle(tester);
    final exit = tester.binding.handleRequestAppExit();
    await _settle(tester);
    expect(find.text('Exit Vaslesh Kon?'), findsOneWidget);
    await _tap(tester, 'Hide');
    expect(await exit, AppExitResponse.cancel);
  });
}
