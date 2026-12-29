import 'dart:async';
import 'dart:ui' show AppExitResponse;

import 'package:flutter/services.dart'
    show MethodChannel, MissingPluginException;
import 'package:material_ui/material_ui.dart';

import '../engine/client.dart';
import '../engine/generated/v1.pb.dart'
    show Choice, Link, Question, QuestionKind, ReportKind;
import '../features/diagnostics/controller.dart';
import '../features/diagnostics/view.dart';
import '../features/help/view.dart';
import '../features/log/controller.dart';
import '../features/log/view.dart';
import '../features/read.dart';
import '../features/settings/controller.dart';
import '../features/settings/view.dart';
import '../features/status/controller.dart';
import '../features/status/view.dart';
import 'dialogs.dart';
import 'shell.dart';

/// The shell with every page connected to the engine. Without a client each page
/// shows its unwired state.
class Pages extends StatefulWidget {
  const Pages({
    super.key,
    this.client,
    this.advanced = false,
    this.exitRequested = false,
  });
  final bool exitRequested;
  final bool advanced;

  final EngineClient? client;

  @override
  State<Pages> createState() => _PagesState();
}

class _PagesState extends State<Pages> {
  final _shell = GlobalKey<AppShellState>();
  final _systemCheck = GlobalKey();
  late final AppLifecycleListener _lifecycle;
  StatusController? _status;
  DraftController? _draft;
  LogController? _log;
  DiagnosticsController? _diagnostics;

  static const _window = MethodChannel('vasleshkon/window');
  bool _closing = false;
  int _trayGeneration = -1;
  static const _logEvery = Duration(seconds: 2);

  Timer? _logTimer;
  FailedChange? _explained;
  String _helpError = '';
  String? _askedId;
  Completer<void>? _questionClosed;

  @override
  void initState() {
    super.initState();
    _lifecycle = AppLifecycleListener(
      onExitRequested: _onExit,
      onShow: () {
        if (_status?.live == true && !_status!.busy) _status!.refresh();
      },
    );
    if (widget.exitRequested) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _native('close');
      });
    }
    if (widget.client case final client?) {
      final status = _status = StatusController(client)..connect();
      _draft = DraftController(client, status)..load();
      _log = LogController(client);
      _diagnostics = DiagnosticsController(client, status);
      status
        ..addListener(_onQuestion)
        ..addListener(_onFailure)
        ..addListener(_syncTray);
    }
  }

  @override
  void dispose() {
    _lifecycle.dispose();
    _logTimer?.cancel();
    _diagnostics?.dispose();
    _draft?.dispose();
    _status?.dispose();
    _log?.dispose();
    widget.client?.close();
    super.dispose();
  }

  // The engine sends no events between operations, so a page reads again when it
  // is opened.
  void _opened(AppPage page) {
    switch (page) {
      case AppPage.details:
      case AppPage.status:
        _status?.refresh();
      case AppPage.settings:
        _status?.refresh();
        _draft?.load();
      case AppPage.log:
        _log?.load();
        _logTimer ??= Timer.periodic(_logEvery, (_) => _followLog());
      case AppPage.diagnostics || AppPage.help:
        break;
    }
  }

  // As the original: not while hidden, minimized or working.
  void _followLog() {
    final state = WidgetsBinding.instance.lifecycleState;
    final visible =
        _shell.currentState?.page == AppPage.log &&
        state != AppLifecycleState.hidden &&
        state != AppLifecycleState.paused;
    if (visible && !(_status?.busy ?? false)) _log?.load(quiet: true);
  }

  void _onFailure() {
    final failed = _status!.failedChange;
    if (failed == null || identical(failed, _explained)) return;
    _explained = failed;
    _explain(failed);
  }

  Future<void> _explain(FailedChange failed) async {
    final dialog = failed.dialog;
    final choice = await showFailure(
      context,
      dialog,
      reason: dialog == FailureDialog.portBusy
          ? _owner(failed.reason)
          : failed.reason,
      detail: failed.detail,
    );
    if (!mounted) return;
    switch (choice) {
      case FailureChoice.close:
        break;
      case FailureChoice.diagnose:
        _showSystemCheck();
        _diagnostics?.checkSystem();
      case FailureChoice.copyReport:
        _showSystemCheck();
        _diagnostics?.copyDebugReport(again: true);
      case FailureChoice.retry:
        _tryAgain(failed);
    }
  }

  void _tryAgain(FailedChange failed) {
    final command = failed.command;
    if (command.hasApply()) {
      _draft?.apply();
    } else if (command.hasStart()) {
      // Only a repair gets past an unfinished setup.
      failed.dialog == FailureDialog.setupUnfinished
          ? _draft?.apply()
          : _status?.start();
    } else if (command.hasStop()) {
      _status?.stop();
    } else {
      _status?.remove();
    }
  }

  void _showSystemCheck() {
    _shell.currentState?.show(AppPage.diagnostics);
    // It is below the connection test. Hidden pages have a layout too.
    final section = _systemCheck.currentContext;
    if (section != null) Scrollable.ensureVisible(section);
  }

  String _owner(String reason) {
    final owner = _status?.snapshot?.problem.portOwner ?? '';
    return owner.isEmpty ? reason : owner;
  }

  Future<void> _native(String method) async {
    try {
      await _window.invokeMethod<void>(method);
    } on MissingPluginException {
      // Only the Windows runner owns a tray.
    }
  }

  void _syncTray() {
    final status = _status!;
    if (!status.live || status.busy || _trayGeneration == status.installs) {
      return;
    }
    _trayGeneration = status.installs;
    if (status.model.phase != StatusPhase.notInstalled) _native('ensureTray');
  }

  Future<AppExitResponse> _onExit() async {
    if (_closing || ModalRoute.of(context)?.isCurrent != true) {
      return AppExitResponse.cancel;
    }
    final status = _status;
    if (status?.busy ?? false) {
      unawaited(showStillWorking(context));
      return AppExitResponse.cancel;
    }
    _closing = true;
    try {
      final choice = await confirmExit(context);
      if (choice == ExitChoice.hide) await _native('minimize');
      if (choice != ExitChoice.exit || !mounted) return AppExitResponse.cancel;
      _showStatus();
      if (status != null && !await status.stopForExit()) {
        if (mounted && ModalRoute.of(context)?.isCurrent == true) {
          unawaited(showExitFailed(context));
        }
        return AppExitResponse.cancel;
      }
      await _native('exitTray');
      return AppExitResponse.exit;
    } finally {
      _closing = false;
    }
  }

  /// Opens the dialog for a new question and closes it when it no longer stands.
  void _onQuestion() {
    final question = _status!.question;
    if (question?.id == _askedId) return;
    _questionClosed?.complete();
    _questionClosed = null;
    _askedId = question?.id;
    if (question == null) return;
    final closed = _questionClosed = Completer<void>();
    _ask(question, closed.future);
  }

  Future<void> _ask(Question question, Future<void> closed) async {
    final choice = await switch (question.kind) {
      QuestionKind.QUESTION_KIND_CONFLICTS => _askConflicts(question, closed),
      QuestionKind.QUESTION_KIND_PORT_PROGRAM ||
      QuestionKind.QUESTION_KIND_PORT_SERVICE => _askPort(question, closed),
      // A question this build cannot show is never agreed to.
      _ => Future.value(Choice.CHOICE_CANCEL),
    };
    if (mounted) _status!.answer(question.id, choice);
  }

  Future<Choice> _askConflicts(Question question, Future<void> closed) async =>
      switch (await askAboutConflicts(
        context,
        question.names,
        closed: closed,
      )) {
        ConflictChoice.cancel => Choice.CHOICE_CANCEL,
        ConflictChoice.installAnyway => Choice.CHOICE_KEEP,
        ConflictChoice.stopAndInstall => Choice.CHOICE_STOP,
      };

  Future<Choice> _askPort(Question question, Future<void> closed) async {
    final stop = await confirmFreePort(
      context,
      owner: question.names.join(', '),
      isService: question.kind == QuestionKind.QUESTION_KIND_PORT_SERVICE,
      closed: closed,
    );
    return stop ? Choice.CHOICE_STOP : Choice.CHOICE_CANCEL;
  }

  // The original shows an operation on the Status page wherever it began.
  void _showStatus() => _shell.currentState?.show(AppPage.status);

  Future<void> _settingsAction(SettingsAction action) async {
    final status = _status;
    final draft = _draft;
    if (status == null || draft == null) return;
    switch (action) {
      case SettingsAction.apply:
        _showStatus();
        draft.apply();
      case SettingsAction.systemDns:
        final on = status.snapshot?.routes.systemDnsCloudflare ?? false;
        _showStatus();
        status.setSystemDns(cloudflare: !on);
      case SettingsAction.fixDiscord:
        if (!await confirmRepairDiscord(context) || !mounted) return;
        _showStatus();
        status.fixDiscord();
      case SettingsAction.clearLog:
        if (!await confirmClearLog(context) || !mounted) return;
        _showStatus();
        status.clearLog();
      case SettingsAction.uninstall:
        if (!await confirmUninstall(context) || !mounted) return;
        _showStatus();
        status.remove();
      case SettingsAction.restoreDefaults:
        draft.restoreDefaults();
    }
  }

  void _diagnosticsAction(DiagnosticsAction action) {
    switch (action) {
      case DiagnosticsAction.start:
        final services = _draft!.draft.services;
        if (services.isEmpty) {
          unawaited(showNoServices(context));
        } else {
          _status!.diagnose(services);
        }
      case DiagnosticsAction.cancel:
        _status?.cancel();
      case DiagnosticsAction.copy:
        _diagnostics?.copyReport();
      case DiagnosticsAction.discord:
        _discordDiagnostics();
      case DiagnosticsAction.report:
        _reportIssue();
      case DiagnosticsAction.check:
        _diagnostics?.checkSystem();
      case DiagnosticsAction.copyDebug:
        _diagnostics?.copyDebugReport();
      case DiagnosticsAction.export:
        _diagnostics?.exportReport();
    }
  }

  // The report goes to the clipboard first, so the form only needs a paste.
  Future<void> _reportIssue() async {
    final diagnostics = _diagnostics!;
    // The original only offers this once a test has run.
    if (!(_status?.test.ran ?? false)) return showTestFirst(context);
    if (!await diagnostics.copyReport() || !mounted) return;
    if (await confirmOpenIssueForm(context)) await diagnostics.openIssueForm();
  }

  Future<void> _openFromHelp(Link link) async {
    final error = await openLink(widget.client!, link);
    if (mounted) setState(() => _helpError = error?.message ?? '');
  }

  Future<void> _discordDiagnostics() async {
    final diagnostics = _diagnostics!;
    final summary = await diagnostics.report(ReportKind.REPORT_KIND_DISCORD);
    if (summary == null || !mounted) return;
    if (!await showDiscordDiagnostics(context, summary)) return;
    final copied = await diagnostics.copy(
      summary,
      done: 'Discord diagnostics copied.',
    );
    if (!copied && mounted) await showCopyFailed(context);
  }

  Widget _listen(List<Listenable?> sources, Widget Function() build) =>
      ListenableBuilder(
        listenable: Listenable.merge(sources),
        builder: (context, _) => build(),
      );

  Widget _statusPage({bool details = false}) => _listen([_status, _draft], () {
    final status = _status?.model ?? const StatusViewModel();
    return StatusView(
      detailsOnly: details,
      model: _draft?.statusModel(status) ?? status,
      onStart: () =>
          _status?.portableIdle ?? false ? _draft?.apply() : _status?.start(),
      onStop: () => _status?.stop(),
      onRetry: () => _status?.refresh(),
      onCancel: () => _status?.cancel(),
      onDismiss: () => _status?.dismissLines(),
      onUpdate: () => _status?.openRelease(),
      onSetup: () {
        if (details) _showStatus();
        _draft?.apply();
      },
      onToggle: (service, on) => _draft?.toggleService(service, on),
    );
  });

  @override
  Widget build(BuildContext context) => AppShell(
    advanced: widget.advanced,
    key: _shell,
    onOpened: _opened,
    pages: [
      _statusPage(),
      _listen([_diagnostics], () {
        return DiagnosticsView(
          model: _diagnostics?.model ?? const DiagnosticsViewModel(),
          onAction: _diagnosticsAction,
          checkKey: _systemCheck,
        );
      }),
      _listen([_log], () {
        return LogView(
          model: _log?.model ?? const LogViewModel(),
          onFilter: () => _log?.toggleIssuesOnly(),
          onCopy: () => _log?.copy(),
          onRefresh: () => _log?.load(),
        );
      }),
      _listen([_draft], () {
        return SettingsView(
          model: _draft?.model ?? const SettingsViewModel(),
          onSwitch: (setting, on) => _draft?.toggle(setting, on),
          onDns: (id) => _draft?.chooseDns(id),
          onMethod: (id) => _draft?.chooseMethod(id),
          onAction: _settingsAction,
        );
      }),
      HelpView(
        model: HelpViewModel(
          available: widget.client != null,
          error: _helpError,
        ),
        onRepository: () => _openFromHelp(Link.LINK_REPOSITORY),
        onAsk: () => _openFromHelp(Link.LINK_QUESTION),
      ),
      _statusPage(details: true),
    ],
  );
}
