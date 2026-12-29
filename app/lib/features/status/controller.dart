import 'dart:async';

import 'package:fixnum/fixnum.dart';
import 'package:flutter/foundation.dart';

import '../../engine/client.dart';
import '../../engine/generated/v1.pb.dart';
import '../../ui/dialogs.dart' show FailureDialog;
import '../read.dart';
import 'view.dart';

class _Pending {
  _Pending(this.command, this.epoch, this.progress);

  final Command command;
  final String epoch;

  /// Null for work that does not start or stop the connection.
  StatusPhase? progress;

  /// Empty until the engine accepts the command.
  String operation = '';
  bool sending = false;

  /// Events may have been lost since it was sent.
  bool missed = false;
  bool cancelSent = false;

  /// Events that arrived before the Accepted reply named the operation.
  final early = <Event>[];
}

/// What a connection test or a system check reported last.
class TestRun {
  final lines = <Line>[];

  /// It ran to its end, whatever it found.
  bool ran = false;
  ActionError? error;

  void _reset() {
    lines.clear();
    ran = false;
    error = null;
  }
}

class FailedChange {
  const FailedChange(this.dialog, this.command, this.reason, this.detail);

  final FailureDialog dialog;
  final Command command;

  /// The last problem the engine reported. Empty when it reported none.
  final String reason;

  /// The engine's technical text, already sanitized. May be empty.
  final String detail;
}

/// Turns engine replies and events into what the Status page shows.
///
/// Only a snapshot changes the shown state. When events may have been missed the
/// state is marked stale and actions stay off until a new snapshot arrives.
class StatusController extends ChangeNotifier {
  StatusController(this._client);

  static const _firstDelay = Duration(milliseconds: 250);
  static const _maxDelay = Duration(seconds: 8);

  final EngineClient _client;
  StreamSubscription<Event>? _events;
  Timer? _retry;
  Duration _delay = _firstDelay;
  bool _disposed = false;
  bool _refreshing = false;
  bool _refreshAgain = false;
  bool _stale = false;

  Snapshot? _snapshot;
  String _epoch = '';
  Int64 _seq = Int64.ZERO;

  // The newest event that arrived while there was no live state to apply it to.
  String _missedEpoch = '';
  Int64 _missedSeq = Int64.ZERO;

  _Pending? _pending;
  // Operations that ended, because events can overtake the Accepted reply.
  final _ended = <String, Failure?>{};
  ActionError? _error;
  ActionError? _readFailure;
  int _commands = 0;
  int _reads = 0;
  String _update = '';

  Question? _question;
  bool _portAsked = false;
  FailedChange? _failed;
  // Lines and questions are not state, so they are deduplicated on their own.
  Int64 _operationSeq = Int64.ZERO;
  final _lines = <Line>[];
  int _installs = 0;

  /// The last state read, for pages that build on it.
  Snapshot? get snapshot => _snapshot;

  /// The state is known and current.
  bool get live => !_stale && _snapshot != null;

  /// One change runs at a time.
  bool get busy => _pending != null;

  /// The last connection test and the last system check. Neither replaces the
  /// other.
  final test = TestRun();
  final check = TestRun();

  /// The one of them that runs now.
  TestRun? get running => _runOf(_pending?.command);
  bool get canCancel {
    final pending = _pending;
    return !_stale &&
        pending != null &&
        pending.operation.isNotEmpty &&
        !pending.cancelSent;
  }

  /// What the running operation waits to have answered.
  Question? get question => _question;
  List<Line> get lines => _lines;

  /// The last failed change that has a dialog of its own.
  FailedChange? get failedChange => _failed;

  /// Counts confirmed installs and removals.
  int get installs => _installs;

  void connect() {
    _refresh();
    _checkUpdate();
  }

  // A failure shows nothing: it is not the same as being up to date.
  Future<void> _checkUpdate() async {
    final reply = await ask(_client, Command(checkUpdate: CheckUpdate()));
    if (_disposed || reply.newerRelease.isEmpty) return;
    _update = reply.newerRelease;
    notifyListeners();
  }

  /// Reads the state now. A failure that cannot be retried only ends this way.
  void refresh() {
    if (_refreshing) return;
    _delay = _firstDelay;
    _refresh();
  }

  /// Connecting sets a portable copy up. Disconnecting or exiting removes it.
  bool get portable => _snapshot?.portable ?? false;

  /// Nothing is set up, and only Connect is missing.
  bool get portableIdle =>
      portable && _snapshot!.phase == Phase.PHASE_NOT_INSTALLED;

  bool get _mustStop =>
      model.canStop || (portable && (_snapshot?.actions.canRemove ?? false));

  void start() {
    if (_snapshot?.actions.canStart ?? false) {
      _act(Command(start: Start()), StatusPhase.starting);
    }
  }

  /// Exit is safe only after a fresh read or a confirmed stop.
  Future<bool> stopForExit() async {
    if (busy || _refreshing) return false;
    final previous = _reads;
    await _refresh();
    if (!live || busy || _disposed || previous == _reads) return false;
    bool stopped() =>
        live &&
        !_mustStop &&
        (model.phase == StatusPhase.stopped ||
            model.phase == StatusPhase.notInstalled ||
            model.phase == StatusPhase.repairNeeded);
    if (!_mustStop) return stopped();
    final done = Completer<bool>();
    void check() {
      if (!busy && !done.isCompleted) {
        done.complete(stopped() && model.error == null);
      }
    }

    addListener(check);
    try {
      stop();
      check();
      return await done.future.timeout(
        const Duration(seconds: 90),
        onTimeout: () => false,
      );
    } finally {
      removeListener(check);
    }
  }

  void stop() {
    if (portable) return remove();
    if (_snapshot?.actions.canStop ?? false) {
      _act(Command(stop: Stop()), StatusPhase.stopping);
    }
  }

  /// Install, repair or apply, whichever [draft] amounts to.
  void apply(Draft draft, {required bool restartApps}) {
    if (_canApply) {
      _act(
        Command(
          apply: Apply(draft: draft, restartApps: restartApps),
        ),
        StatusPhase.starting,
      );
    }
  }

  void remove() {
    if (_snapshot?.actions.canRemove ?? false) {
      _act(Command(remove: Remove()), StatusPhase.stopping);
    }
  }

  void fixDiscord() {
    if (_snapshot?.actions.canFixDiscord ?? false) {
      _act(Command(fixDiscord: FixDiscord()));
    }
  }

  void setSystemDns({required bool cloudflare}) {
    if (_canApply) {
      _act(Command(setSystemDns: SetSystemDns(cloudflare: cloudflare)));
    }
  }

  void clearLog() {
    if (_canApply) _act(Command(clearLog: ClearLog()));
  }

  // A test changes nothing, so it only needs a free engine.
  void diagnose(List<Service> services) =>
      _act(Command(diagnose: Diagnose(services: services)));

  /// Checks Windows and the installation as soon as the engine is free, and
  /// returns when the check ended.
  Future<void> checkSystem() async {
    // Right after a failed change the state is still being read again.
    await _until(() => !busy && (live || _readFailure != null));
    if (_disposed) return;
    if (!live) {
      check
        .._reset()
        ..error = _readFailure;
      return notifyListeners();
    }
    _act(Command(diagnose: Diagnose(system: true)));
    await _until(() => !busy);
  }

  Future<void> _until(bool Function() ready) {
    final done = Completer<void>();
    void look() {
      if (done.isCompleted || !ready()) return;
      removeListener(look);
      done.complete();
    }

    addListener(look);
    look();
    return done.future;
  }

  bool get _canApply => _snapshot?.actions.canApply ?? false;

  /// Asks the engine to stop. How it ended still arrives as an event.
  Future<void> cancel() async {
    final pending = _pending;
    if (pending == null || !canCancel) return;
    pending.cancelSent = true;
    _question = null;
    notifyListeners();
    final reply = await ask(
      _client,
      Command(cancel: Cancel(operationId: pending.operation)),
    );
    if (_disposed || _pending != pending) return;
    // It never arrived, so it can be asked again.
    if (reply.failure.code == ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE) {
      pending.cancelSent = false;
      notifyListeners();
    }
  }

  /// Ignored when [questionId] is no longer being asked.
  void answer(String questionId, Choice choice) {
    final pending = _pending;
    if (pending == null || _question?.id != questionId) return;
    _question = null;
    // The port should be free after this, so a busy one is news to the user.
    if (choice == Choice.CHOICE_STOP) _portAsked = false;
    notifyListeners();
    ask(
      _client,
      Command(
        answer: Answer(
          operationId: pending.operation,
          questionId: questionId,
          choice: choice,
        ),
      ),
    );
  }

  Future<void> openRelease() async {
    final error = await openLink(_client, Link.LINK_LATEST_RELEASE);
    if (_disposed || error == null) return;
    _error = error;
    notifyListeners();
  }

  /// Puts the report of a finished operation away.
  void dismissLines() {
    if (busy) return;
    _lines.clear();
    notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _retry?.cancel();
    _events?.cancel();
    super.dispose();
  }

  void _act(Command command, [StatusPhase? progress]) {
    if (_stale || _pending != null || _snapshot == null) return;
    command
      ..id = _nextId()
      ..expectedRevision = _snapshot!.revision;
    _error = null;
    _ended.clear();
    _question = null;
    _portAsked = false;
    _failed = null;
    _operationSeq = Int64.ZERO;
    final run = _runOf(command);
    run == null ? _lines.clear() : run._reset();
    _pending = _Pending(command, _epoch, progress);
    notifyListeners();
    _send();
  }

  TestRun? _runOf(Command? command) =>
      command == null || !command.hasDiagnose()
      ? null
      : command.diagnose.system
      ? check
      : test;

  String _nextId() => '${DateTime.now().microsecondsSinceEpoch}-${_commands++}';

  Future<void> _send() async {
    final pending = _pending!..sending = true;
    Reply? reply;
    try {
      reply = await _client.send(pending.command);
    } on EngineException {
      // Retried with the same id after the next snapshot.
    }
    pending.sending = false;
    if (_disposed || _pending != pending) return;
    if (reply == null) return _lost();

    switch (reply.whichResult()) {
      case Reply_Result.accepted:
        pending.operation = reply.accepted.operationId;
        _delay = _firstDelay;
        for (final event in pending.early) {
          if (_pending == pending && event.operationId == pending.operation) {
            _onOperationEvent(event);
          }
        }
        pending.early.clear();
        if (_pending == pending && _ended.containsKey(pending.operation)) {
          return _finish(_ended[pending.operation], ran: true);
        }
      case Reply_Result.snapshot:
        final snapshot = reply.snapshot;
        final current =
            !_stale && snapshot.epoch == _epoch && snapshot.seq >= _seq;
        if (current) {
          _snapshot = snapshot;
          _seq = snapshot.seq;
        }
        _finish(null, installed: true);
        if (!current) _resync();
        return;
      case Reply_Result.failure:
        return _finish(reply.failure);
      // Not an answer to a change.
      case Reply_Result.catalog ||
          Reply_Result.draft ||
          Reply_Result.log ||
          Reply_Result.report ||
          Reply_Result.newerRelease ||
          Reply_Result.notSet:
        return _finish(Failure());
    }
    notifyListeners();
  }

  /// Ends the pending operation. Only [installed] says the engine confirmed
  /// the state it leaves behind.
  void _finish(Failure? failure, {bool installed = false, bool ran = false}) {
    final command = _pending!.command;
    _pending = null;
    _question = null;
    final run = _runOf(command);
    if (failure == null) {
      run?.ran = true;
      if (installed && (command.hasApply() || command.hasRemove())) {
        _installs++;
      }
      return notifyListeners();
    }
    final dialog = ran ? _dialogFor(command, failure.code) : null;
    if (run != null) {
      run.error = errorFor(failure.code);
    } else if (dialog != null) {
      final reason = _lines.lastWhere(
        (line) => line.severity == Severity.SEVERITY_BAD,
        orElse: Line.new,
      );
      _failed = FailedChange(dialog, command, reason.text, failure.detail);
    } else {
      _error = errorFor(failure.code);
    }
    _resync();
  }

  FailureDialog? _dialogFor(Command command, ErrorCode code) {
    final stopping = command.hasStop() || command.hasRemove();
    if (!stopping && !command.hasApply() && !command.hasStart()) return null;
    return switch (code) {
      ErrorCode.ERROR_CODE_UNSUPPORTED when command.hasApply() =>
        FailureDialog.unsupportedPc,
      // Someone who just declined to free the port knows about it.
      ErrorCode.ERROR_CODE_PORT_BUSY when !_portAsked => FailureDialog.portBusy,
      ErrorCode.ERROR_CODE_ROUTE_INCOMPLETE => FailureDialog.hostsFile,
      ErrorCode.ERROR_CODE_DNS_FAILED => FailureDialog.dns,
      ErrorCode.ERROR_CODE_WINDOWS_COMPONENT => FailureDialog.windowsComponent,
      ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE =>
        stopping ? FailureDialog.notStopped : FailureDialog.notStarted,
      ErrorCode.ERROR_CODE_FILES_MISSING => FailureDialog.filesMissing,
      ErrorCode.ERROR_CODE_PERMISSION_DENIED => FailureDialog.permission,
      ErrorCode.ERROR_CODE_SETUP_FAILED => FailureDialog.setupFailed,
      ErrorCode.ERROR_CODE_SETUP_UNFINISHED => FailureDialog.setupUnfinished,
      _ => null,
    };
  }

  void _listen() {
    _events ??= _client.events.listen(
      _onEvent,
      onError: (Object _) => _lost(),
      onDone: () {
        _events = null;
        _lost();
      },
    );
  }

  void _onEvent(Event event) {
    if (_disposed) return;
    final terminal =
        event.hasConfirmed() || event.hasFailed() || event.hasFinished();
    if (terminal && event.epoch == _epoch && event.operationId.isNotEmpty) {
      _ended[event.operationId] = switch (event.whichPayload()) {
        Event_Payload.failed => event.failed,
        Event_Payload.finished => _exit(event.finished),
        _ => null,
      };
    }
    // These are for the operation, even while the state is stale.
    final pending = _pending;
    if (pending != null &&
        event.epoch == pending.epoch &&
        event.operationId.isNotEmpty) {
      if (pending.operation.isEmpty) {
        pending.early.add(event);
      } else if (event.operationId == pending.operation) {
        _onOperationEvent(event);
      }
    }
    if (_stale || _snapshot == null) return _miss(event);
    // Another epoch means the engine restarted.
    if (event.epoch != _epoch) return _resync();
    if (event.seq <= _seq) return;
    if (event.seq != _seq + 1) {
      _miss(event);
      return _resync();
    }
    _seq = event.seq;

    final ours =
        event.operationId.isNotEmpty &&
        event.operationId == _pending?.operation;
    switch (event.whichPayload()) {
      case Event_Payload.progress:
        // Progress never shows a finished state.
        final phase = _phaseOf(event.progress);
        if (ours &&
            (phase == StatusPhase.starting || phase == StatusPhase.stopping)) {
          _pending!.progress = phase;
        }
      case Event_Payload.confirmed:
        _snapshot = event.confirmed;
        if (ours) return _finish(null, installed: true);
      case Event_Payload.failed:
        if (ours) return _finish(event.failed, ran: true);
      // Handled with the operation above.
      case Event_Payload.finished ||
          Event_Payload.line ||
          Event_Payload.question ||
          Event_Payload.notSet:
        break;
    }
    notifyListeners();
  }

  void _onOperationEvent(Event event) {
    if (event.seq <= _operationSeq) return;
    _operationSeq = event.seq;
    switch (event.whichPayload()) {
      case Event_Payload.line:
        (running?.lines ?? _lines).add(event.line);
        notifyListeners();
      case Event_Payload.question:
        _question = event.question;
        _portAsked =
            event.question.kind != QuestionKind.QUESTION_KIND_CONFLICTS;
        notifyListeners();
      case Event_Payload.finished:
        _finish(_exit(event.finished), ran: true);
      case Event_Payload.progress ||
          Event_Payload.confirmed ||
          Event_Payload.failed ||
          Event_Payload.notSet:
        break;
    }
  }

  // A test ends with 0, with 6 when a service failed it, or with 1 when it was
  // cancelled or could not run.
  Failure? _exit(Finished finished) {
    final pending = _pending;
    if (finished.code == 0 || (running != null && finished.code == 6)) {
      return null;
    }
    return Failure(
      code: pending?.cancelSent ?? false
          ? ErrorCode.ERROR_CODE_CANCELLED
          : ErrorCode.ERROR_CODE_TEST_FAILED,
    );
  }

  void _miss(Event event) {
    if (event.epoch != _missedEpoch || event.seq > _missedSeq) {
      _missedEpoch = event.epoch;
      _missedSeq = event.seq;
    }
  }

  /// Fetches a snapshot now because the shown state can no longer be trusted.
  void _resync() {
    _stale = true;
    _pending?.missed = true;
    notifyListeners();
    _refresh();
  }

  /// Like [_resync], but waits longer after each failed attempt.
  void _lost() {
    if (_disposed) return;
    _stale = true;
    _pending?.missed = true;
    // The engine can no longer be answered.
    _question = null;
    if (_refreshing) _refreshAgain = true;
    notifyListeners();
    _retryLater();
  }

  void _retryLater() {
    if (_retry != null) return;
    _retry = Timer(_delay, () {
      _retry = null;
      _refresh();
    });
    _delay = _delay * 2 > _maxDelay ? _maxDelay : _delay * 2;
  }

  Future<void> _refresh() async {
    if (_disposed) return;
    if (_refreshing) {
      _refreshAgain = true;
      return;
    }
    _retry?.cancel();
    _retry = null;
    _listen();
    _refreshing = true;
    Reply? reply;
    try {
      reply = await _client.send(
        Command(id: _nextId(), refreshStatus: RefreshStatus()),
      );
    } on EngineException {
      // Handled below.
    }
    _refreshing = false;
    if (_disposed) return;
    final again = _refreshAgain;
    _refreshAgain = false;
    if (reply == null) return _lost();
    if (!reply.hasSnapshot()) {
      _stale = true;
      _readFailure = errorFor(reply.failure.code);
      notifyListeners();
      if (reply.failure.retryable) _retryLater();
      return;
    }

    final snapshot = reply.snapshot;
    final outdated =
        snapshot.epoch == _missedEpoch && snapshot.seq < _missedSeq;
    if (again || outdated) return _retryLater();
    _snapshot = snapshot;
    _epoch = snapshot.epoch;
    _seq = snapshot.seq;
    _stale = false;
    _readFailure = null;
    _reads++;
    _settle(snapshot);
    notifyListeners();
  }

  /// Decides what became of a command once the state is known again.
  void _settle(Snapshot snapshot) {
    final pending = _pending;
    if (pending == null) {
      _delay = _firstDelay;
    } else if (snapshot.epoch != pending.epoch) {
      // A restarted engine has forgotten the id, so a retry could run twice.
      _unconfirmed();
    } else if (pending.operation.isEmpty) {
      if (!pending.sending) _send();
    } else if (snapshot.activeOperation == pending.operation) {
      pending.missed = false;
    } else if (_ended.containsKey(pending.operation)) {
      final failure = _ended[pending.operation];
      _finish(failure, installed: failure == null, ran: true);
    } else if (pending.missed) {
      _unconfirmed();
    }
    // Otherwise the confirmation is still on its way.
  }

  void _unconfirmed() {
    // A lost check says so on its own page.
    if (running == check) {
      check.error = ActionError.unconfirmed;
    } else {
      _error = ActionError.unconfirmed;
    }
    _pending = null;
    _question = null;
  }

  StatusViewModel get model {
    final snapshot = _snapshot;
    if (snapshot == null) {
      return StatusViewModel(
        phase: _stale ? StatusPhase.readError : StatusPhase.loading,
        error: _readFailure,
        canRetry: _stale,
      );
    }
    final idle = !_stale && _pending == null;
    final accepted = _pending?.operation.isNotEmpty ?? false;
    final services = {
      for (final service in snapshot.services) ?_services[service],
    };
    final routes = snapshot.routes;
    return StatusViewModel(
      phase:
          (accepted ? _pending!.progress : null) ??
          (portableIdle ? StatusPhase.stopped : _phaseOf(snapshot.phase)),
      busy: busy,
      canCancel: canCancel && running == null,
      lines: [for (final line in _lines) entryFor(line)],
      stale: _stale,
      canRetry: _stale && _readFailure != null,
      error: _readFailure ?? _error,
      setup: switch (snapshot.actions.setup) {
        SetupAction.SETUP_ACTION_INSTALL => SetupButton.install,
        SetupAction.SETUP_ACTION_REPAIR => SetupButton.repair,
        SetupAction.SETUP_ACTION_APPLY => SetupButton.apply,
        _ => SetupButton.none,
      },
      // The draft decides whether setup is possible.
      canSetup: false,
      canStart:
          idle &&
          (snapshot.actions.canStart ||
              (portableIdle && snapshot.actions.canApply)),
      canStop: idle && snapshot.actions.canStop,
      selected: services,
      applied: services,
      mode: snapshot.applied.mode,
      learnedMethod: snapshot.applied.learnedMethod,
      dns: routes.systemDnsCloudflare
          ? DnsRoute.systemCloudflare
          : routes.dnsRule
          ? DnsRoute.localRule
          : routes.hosts
          ? DnsRoute.builtIn
          : DnsRoute.none,
      startup: switch (snapshot.startup) {
        Startup.STARTUP_ABSENT => StartupFact.absent,
        Startup.STARTUP_AUTOMATIC => StartupFact.automatic,
        Startup.STARTUP_MANUAL => StartupFact.manual,
        Startup.STARTUP_NEEDS_REPAIR => StartupFact.needsRepair,
        _ => StartupFact.unknown,
      },
      bridge: switch (snapshot.bridge) {
        BridgeState.BRIDGE_STATE_ON => BridgeFact.on,
        BridgeState.BRIDGE_STATE_OFF_IN_SETTINGS => BridgeFact.offInSettings,
        BridgeState.BRIDGE_STATE_STOPPED => BridgeFact.stopped,
        _ => BridgeFact.notApplicable,
      },
      conflicts: snapshot.problem.conflicts.names,
      portOwner: snapshot.problem.portOwner,
      latestEvent: snapshot.latestEvent,
      setupUnfinished:
          snapshot.setupUnfinished && snapshot.activeOperation.isEmpty,
      readOnly: !_stale && !snapshot.actions.canApply,
      update: _update,
    );
  }
}

final _services = {
  Service.SERVICE_DISCORD: StatusService.discord,
  Service.SERVICE_ROBLOX: StatusService.roblox,
  Service.SERVICE_WATTPAD: StatusService.wattpad,
};

StatusPhase _phaseOf(Phase phase) => switch (phase) {
  Phase.PHASE_NOT_INSTALLED => StatusPhase.notInstalled,
  Phase.PHASE_REPAIR_NEEDED => StatusPhase.repairNeeded,
  Phase.PHASE_STOPPED => StatusPhase.stopped,
  Phase.PHASE_RUNNING => StatusPhase.running,
  Phase.PHASE_STARTING => StatusPhase.starting,
  Phase.PHASE_STOPPING => StatusPhase.stopping,
  _ => StatusPhase.unknown,
};
