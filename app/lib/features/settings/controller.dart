import '../../engine/client.dart';
import '../../engine/generated/v1.pb.dart';
import '../read.dart';
import '../status/controller.dart';
import '../status/view.dart';
import 'view.dart';

const _switchServices = {
  StatusService.discord: Service.SERVICE_DISCORD,
  StatusService.roblox: Service.SERVICE_ROBLOX,
  StatusService.wattpad: Service.SERVICE_WATTPAD,
};

/// The choices on the Status and Settings pages, and what the engine says they
/// would do. Nothing here changes the machine.
///
/// A choice the user has not touched follows the installation, or the engine's
/// defaults when nothing is installed. A touched one stays through snapshots.
class DraftController extends Controller {
  DraftController(this._client, this._status) {
    _status.addListener(_onStatus);
  }

  final EngineClient _client;
  final StatusController _status;

  Catalog? _catalog;
  bool _loading = false;
  ActionError? _catalogError;

  Set<StatusService>? _services;
  String? _mode;
  String? _dns;
  bool? _bridge;
  bool? _tray;
  bool? _manualConnect;
  bool? _problemsOnly;

  Snapshot? _seen;
  DraftState? _state;
  ActionError? _error;
  // Only the answer to the newest question counts.
  int _asked = 0;
  bool _evaluating = false;
  int _installs = 0;

  /// Reads the choices once. A later call retries after a failure.
  Future<void> load() async {
    if (_catalog != null || _loading) return;
    _loading = true;
    changed();
    final reply = await ask(_client, Command(getCatalog: GetCatalog()));
    _loading = false;
    if (disposed) return;
    if (reply.hasCatalog()) {
      _catalog = reply.catalog;
      _catalogError = null;
      _evaluate();
    } else {
      _catalogError = errorFor(reply.failure.code);
    }
    changed();
  }

  void toggleService(StatusService service, bool on) {
    final services = {..._draftServices};
    on ? services.add(service) : services.remove(service);
    _services = _same(services, _baseServices) ? null : services;
    _edited();
  }

  void toggle(SettingsSwitch setting, bool on) {
    switch (setting) {
      case SettingsSwitch.bridge:
        _bridge = on == _base.bridge ? null : on;
      case SettingsSwitch.tray:
        _tray = on == _base.tray ? null : on;
      case SettingsSwitch.autoConnect:
        _manualConnect = on == !_base.manualConnect ? null : !on;
      case SettingsSwitch.problemsOnlyLog:
        _problemsOnly = on == _base.problemsOnlyLog ? null : on;
    }
    _edited();
  }

  void chooseDns(String id) {
    _dns = id == _base.dns ? null : id;
    _edited();
  }

  void chooseMethod(String id) {
    _mode = id == _base.mode ? null : id;
    _edited();
  }

  /// The engine's recommended settings. The services stay as chosen.
  void restoreDefaults() {
    final defaults = _catalog?.defaults;
    if (defaults == null) return;
    chooseDns(defaults.dns);
    chooseMethod(defaults.mode);
    toggle(SettingsSwitch.bridge, defaults.bridge);
    toggle(SettingsSwitch.tray, defaults.tray);
    toggle(SettingsSwitch.autoConnect, !defaults.manualConnect);
    toggle(SettingsSwitch.problemsOnlyLog, defaults.problemsOnlyLog);
  }

  /// The engine has judged exactly these choices and allows them now.
  bool get canSetup =>
      (_status.snapshot?.actions.canApply ?? false) &&
      !_status.busy &&
      !_evaluating &&
      _state != null &&
      _state!.problem == ErrorCode.ERROR_CODE_UNSPECIFIED &&
      _setup != SetupButton.none;

  void apply() {
    if (canSetup) {
      _status.apply(draft, restartApps: _state!.restartsDiscord);
    }
  }

  @override
  void dispose() {
    _status.removeListener(_onStatus);
    super.dispose();
  }

  /// What the installation has, or a fresh install would.
  Draft get _base {
    final snapshot = _status.snapshot;
    final defaults = _catalog?.defaults ?? Draft();
    final installed = snapshot != null && snapshot.applied.mode.isNotEmpty;
    final applied = snapshot?.applied ?? Settings();
    return Draft(
      services: snapshot == null || snapshot.services.isEmpty
          ? defaults.services
          : snapshot.services,
      mode: installed ? applied.mode : defaults.mode,
      dns: installed ? applied.dns : defaults.dns,
      bridge: installed ? applied.bridge : defaults.bridge,
      tray: installed ? applied.tray : defaults.tray,
      manualConnect: installed ? applied.manualConnect : defaults.manualConnect,
      problemsOnlyLog: installed
          ? applied.problemsOnlyLog
          : defaults.problemsOnlyLog,
    );
  }

  Set<StatusService> get _baseServices {
    final base = _base.services;
    return {
      for (final entry in _switchServices.entries)
        if (base.contains(entry.value)) entry.key,
    };
  }

  Set<StatusService> get _draftServices => _services ?? _baseServices;

  Draft get draft {
    final base = _base;
    final services = _draftServices;
    return Draft(
      services: [
        for (final entry in _switchServices.entries)
          if (services.contains(entry.key)) entry.value,
      ],
      mode: _mode ?? base.mode,
      dns: _dns ?? base.dns,
      bridge: _bridge ?? base.bridge,
      // A portable copy leaves no sign-in task. After a crash its service has to
      // start at boot, because the routes still lead to it.
      tray: !_status.portable && (_tray ?? base.tray),
      manualConnect:
          !_status.portable && (_manualConnect ?? base.manualConnect),
      problemsOnlyLog: _problemsOnly ?? base.problemsOnlyLog,
    );
  }

  static bool _same(Set<StatusService> a, Set<StatusService> b) =>
      a.length == b.length && a.containsAll(b);

  void _onStatus() {
    if (_status.installs != _installs) {
      // The installation now holds what was chosen.
      _installs = _status.installs;
      _services = null;
      _mode = _dns = null;
      _bridge = _tray = _manualConnect = _problemsOnly = null;
    }
    if (!identical(_status.snapshot, _seen)) _evaluate();
    changed();
  }

  void _edited() {
    _evaluate();
    changed();
  }

  Future<void> _evaluate() async {
    _seen = _status.snapshot;
    if (_catalog == null || _seen == null) return;
    final asked = ++_asked;
    _evaluating = true;
    final reply = await ask(
      _client,
      Command(evaluateDraft: EvaluateDraft(draft: draft)),
    );
    if (disposed || asked != _asked) return;
    _evaluating = false;
    if (reply.hasDraft()) {
      _state = reply.draft;
      _error = null;
    } else {
      _state = null;
      _error = errorFor(reply.failure.code);
      if (reply.failure.code == ErrorCode.ERROR_CODE_STALE_REVISION) {
        _status.refresh();
      }
    }
    changed();
  }

  SetupButton get _setup =>
      switch (_state?.setup ?? _status.snapshot?.actions.setup) {
        SetupAction.SETUP_ACTION_INSTALL => SetupButton.install,
        SetupAction.SETUP_ACTION_REPAIR => SetupButton.repair,
        SetupAction.SETUP_ACTION_APPLY => SetupButton.apply,
        _ => SetupButton.none,
      };

  /// Why the engine would refuse the draft. Empty when it would not.
  String get _problem => switch (_state?.problem) {
    ErrorCode.ERROR_CODE_INVALID_SELECTION =>
      _draftServices.isEmpty
          ? 'Select at least one service.'
          : 'A selected option is not available in this version.',
    ErrorCode.ERROR_CODE_SERVICE_UNAVAILABLE =>
      'The current state could not be read.',
    ErrorCode.ERROR_CODE_CONFIG_INVALID =>
      'The saved settings could not be read.',
    _ => '',
  };

  /// The Status page with the draft laid over the engine's state.
  StatusViewModel statusModel(StatusViewModel status) {
    if (_catalog == null || _status.snapshot == null) return status;
    final idle = _status.portableIdle;
    return status.copyWith(
      selected: _draftServices,
      // Connect takes the choices along, so none of them is waiting.
      applied: idle ? _draftServices : null,
      canStart: idle ? canSetup : null,
      setup: idle ? SetupButton.none : _setup,
      canSetup: canSetup,
      canSelect: !_status.busy,
      draftProblem: _problem,
    );
  }

  SettingsViewModel get model {
    final catalog = _catalog;
    final snapshot = _status.snapshot;
    final error = _catalogError ?? _error;
    if (catalog == null || snapshot == null) {
      return SettingsViewModel(busy: _loading, error: error?.message ?? '');
    }
    final choices = draft;
    final actions = snapshot.actions;
    final idle = !_status.busy;
    final canChange = actions.canApply && idle;
    final changedFields = _state?.changed.isNotEmpty ?? false;
    final install = _setup == SetupButton.install;
    final portable = _status.portable;
    return SettingsViewModel(
      available: true,
      version: catalog.version.isEmpty ? '' : 'Version ${catalog.version}',
      busy: !idle,
      canApply: canSetup && ((install && !portable) || changedFields),
      canSystemDns: canChange,
      canClearLog: canChange,
      canFixDiscord: actions.canFixDiscord && idle,
      canUninstall: actions.canRemove && idle,
      portable: portable,
      on: {
        if (choices.bridge) SettingsSwitch.bridge,
        if (choices.tray) SettingsSwitch.tray,
        if (!choices.manualConnect) SettingsSwitch.autoConnect,
        if (choices.problemsOnlyLog) SettingsSwitch.problemsOnlyLog,
      },
      dns: choices.dns,
      method: choices.mode,
      dnsChoices: catalog.dns,
      methods: catalog.modes,
      systemDnsCloudflare: snapshot.routes.systemDnsCloudflare,
      hint: switch (_setup) {
        SetupButton.none => SettingsHint.none,
        SetupButton.install when portable => SettingsHint.portable,
        SetupButton.install => SettingsHint.notInstalled,
        // A half-finished setup is not installed, as the original saw it.
        _ when snapshot.phase == Phase.PHASE_REPAIR_NEEDED =>
          SettingsHint.repairFirst,
        _ when changedFields => SettingsHint.unsaved,
        _ => SettingsHint.applied,
      },
      setup: _status.portableIdle ? SetupButton.none : _setup,
      problem: _problem,
      restartsDiscord: _state?.restartsDiscord ?? false,
      readOnly: !actions.canApply,
      canRestore: true,
      error: error?.message ?? '',
    );
  }
}
