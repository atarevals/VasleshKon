import 'dart:math' as math;

import 'package:flutter/foundation.dart' show setEquals;
import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';

part 'network_map.dart';

enum StatusPhase {
  loading,
  notInstalled,
  repairNeeded,
  stopped,
  running,
  starting,
  stopping,
  unknown,
  readError,
}

enum SetupButton { none, install, repair, apply }

enum StatusService {
  discord('Discord', 'Chat and voice'),
  roblox('Roblox', 'Sign-in and games'),
  wattpad('Wattpad', 'Stories and covers');

  const StatusService(this.title, this.subtitle);

  final String title;
  final String subtitle;
}

enum DnsRoute { none, systemCloudflare, localRule, builtIn }

enum StartupFact { absent, automatic, manual, needsRepair, unknown }

enum BridgeFact { notApplicable, on, offInSettings, stopped }

/// Why the last request did not succeed.
enum ActionError {
  changed('The status changed before your request. Check it and try again.'),
  permissionDenied('Windows did not allow this action.'),
  portBusy('Another program is using port 443. VasleshKon needs this port.'),
  serviceUnavailable('The VasleshKon service is not responding.'),
  incompatible('This app and the VasleshKon service are different versions.'),
  unconfirmed(
    'The connection was lost before your request was confirmed. '
    'Check the status and try again.',
  ),
  unsupported('This version cannot do that yet.'),
  configInvalid('The saved settings could not be read.'),
  windowsComponent('A part of Windows that VasleshKon needs is not available.'),
  dnsFailed('The Windows DNS settings could not be changed.'),
  filesMissing('Files are missing. Download VasleshKon again from GitHub.'),
  setupFailed('One step failed, so everything was put back as it was.'),
  setupUnfinished('The last setup did not finish. Repair VasleshKon.'),
  copyFailed('The text could not be copied.'),
  exportFailed('The report could not be saved.'),
  testFailed('The operation did not finish successfully.'),
  cancelled('The operation was cancelled.'),
  browserFailed('The browser could not be opened.'),
  failed('The action did not complete. Check the log and try again.');

  const ActionError(this.message);

  final String message;
}

/// What the Status page shows. Rust decides the phase and the enabled flags.
@immutable
class StatusViewModel {
  const StatusViewModel({
    this.phase = StatusPhase.loading,
    this.stale = false,
    this.error,
    this.setup = SetupButton.none,
    this.canSetup = true,
    this.canRetry = false,
    this.canStart = false,
    this.canStop = false,
    this.canSelect = false,
    this.selected = const {},
    this.applied = const {},
    this.mode = '',
    this.learnedMethod = '',
    this.dns = DnsRoute.none,
    this.startup = StartupFact.absent,
    this.bridge = BridgeFact.notApplicable,
    this.conflicts = const [],
    this.portOwner = '',
    this.latestEvent = '',
    this.setupUnfinished = false,
    this.readOnly = false,
    this.update = '',
    this.draftProblem = '',
    this.busy = false,
    this.canCancel = false,
    this.lines = const [],
  });

  final StatusPhase phase;

  /// The last known state, which may be out of date.
  final bool stale;
  final ActionError? error;
  final SetupButton setup;
  final bool canSetup;

  /// Offers to read the state again.
  final bool canRetry;
  final bool canStart;
  final bool canStop;
  final bool canSelect;

  /// Services switched on in the draft.
  final Set<StatusService> selected;

  /// Services the installation currently has.
  final Set<StatusService> applied;

  /// Empty when nothing is installed.
  final String mode;
  final String learnedMethod;
  final DnsRoute dns;
  final StartupFact startup;
  final BridgeFact bridge;
  final List<String> conflicts;
  final String portOwner;
  final String latestEvent;

  /// An interrupted setup left work behind.
  final bool setupUnfinished;

  /// This version cannot change the computer.
  final bool readOnly;

  /// Tag of a newer release. Empty shows nothing.
  final String update;

  /// Why the chosen services cannot be applied.
  final String draftProblem;

  /// An operation is running.
  final bool busy;
  final bool canCancel;

  /// What the running or last operation reported.
  final List<Entry> lines;

  StatusViewModel copyWith({
    required Set<StatusService> selected,
    required SetupButton setup,
    required bool canSelect,
    required String draftProblem,
    required bool canSetup,
    Set<StatusService>? applied,
    bool? canStart,
  }) => StatusViewModel(
    phase: phase,
    stale: stale,
    error: error,
    setup: setup,
    canSetup: canSetup,
    canRetry: canRetry,
    canStart: canStart ?? this.canStart,
    canStop: canStop,
    canSelect: canSelect,
    selected: selected,
    applied: applied ?? this.applied,
    mode: mode,
    learnedMethod: learnedMethod,
    dns: dns,
    startup: startup,
    bridge: bridge,
    conflicts: conflicts,
    portOwner: portOwner,
    latestEvent: latestEvent,
    setupUnfinished: setupUnfinished,
    readOnly: readOnly,
    update: update,
    draftProblem: draftProblem,
    busy: busy,
    canCancel: canCancel,
    lines: lines,
  );
}

class StatusView extends StatelessWidget {
  const StatusView({
    super.key,
    required this.model,
    this.detailsOnly = false,
    required this.onStart,
    required this.onStop,
    required this.onSetup,
    required this.onToggle,
    required this.onRetry,
    required this.onCancel,
    required this.onDismiss,
    required this.onUpdate,
  });

  final StatusViewModel model;
  final bool detailsOnly;
  final VoidCallback onStart;
  final VoidCallback onStop;
  final VoidCallback onSetup;
  final void Function(StatusService service, bool on) onToggle;
  final VoidCallback onRetry;
  final VoidCallback onCancel;
  final VoidCallback onDismiss;
  final VoidCallback onUpdate;

  bool get _install => model.phase == StatusPhase.notInstalled;
  bool get _active => model.phase == StatusPhase.running && !model.stale;
  bool get _changed => model.setup == SetupButton.apply;
  bool get _needsRepair => model.phase == StatusPhase.repairNeeded;

  VoidCallback? get _powerAction {
    if (model.busy ||
        model.stale ||
        model.canRetry ||
        model.canCancel ||
        model.phase == StatusPhase.starting ||
        model.phase == StatusPhase.stopping) {
      return null;
    }
    if (model.canStop) return onStop;
    if (model.phase != StatusPhase.stopped ||
        _changed ||
        !model.canStart ||
        model.draftProblem.isNotEmpty ||
        (model.canSelect && !setEquals(model.selected, model.applied))) {
      return null;
    }
    return onStart;
  }

  @override
  Widget build(BuildContext context) {
    final (title, sub) = _copy();
    if (detailsOnly) {
      return PageBody(
        children: [
          _facts(context, MediaQuery.sizeOf(context).width > 800 ? 4 : 2),
          const SizedBox(height: 12),
          for (final service in StatusService.values) ...[
            _serviceCard(context, service),
            const SizedBox(height: 8),
          ],
          if (model.draftProblem.isNotEmpty) Notice(model.draftProblem),
          if (model.readOnly) const Notice(readOnlyReason, error: false),
          Align(
            alignment: Alignment.centerRight,
            child: FilledButton(
              onPressed:
                  model.canSetup &&
                      model.setup != SetupButton.none &&
                      !model.stale
                  ? onSetup
                  : null,
              child: Text(
                _install
                    ? 'Install'
                    : _changed
                    ? 'Apply changes'
                    : 'Repair',
              ),
            ),
          ),
          if (model.lines.isNotEmpty && !model.busy) ...[
            const SizedBox(height: 12),
            Panel(
              children: [
                const Text(
                  'Last operation',
                  style: TextStyle(fontWeight: FontWeight.w600),
                ),
                for (final line in model.lines) EntryRow(line),
                TextButton(onPressed: onDismiss, child: const Text('Dismiss')),
              ],
            ),
          ],
        ],
      );
    }
    final ready =
        model.phase == StatusPhase.stopped ||
        _active ||
        (model.applied.isNotEmpty &&
            (model.phase == StatusPhase.starting ||
                model.phase == StatusPhase.stopping)) ||
        model.canStop;
    final caption = model.stale ? 'Last known: $title' : title;
    final pending =
        model.busy ||
        model.phase == StatusPhase.loading ||
        model.phase == StatusPhase.starting ||
        model.phase == StatusPhase.stopping;
    final interrupted = model.stale || model.phase == StatusPhase.readError;
    return LayoutBuilder(
      builder: (context, bounds) => SingleChildScrollView(
        padding: const EdgeInsets.fromLTRB(18, 4, 18, 14),
        child: ConstrainedBox(
          constraints: BoxConstraints(
            minHeight: math.max(0, bounds.maxHeight - 18),
          ),
          child: Center(
            child: ConstrainedBox(
              constraints: const BoxConstraints(maxWidth: 540),
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Semantics(
                    liveRegion: true,
                    container: true,
                    excludeSemantics: true,
                    label: 'Status: $caption. $sub',
                    child:
                        ((_install && !pending) ||
                                model.phase == StatusPhase.stopped ||
                                _active) &&
                            !interrupted
                        ? const SizedBox.shrink()
                        : Row(
                            mainAxisAlignment: MainAxisAlignment.center,
                            children: [
                              _StatusLight(
                                interrupted ? StatusPhase.unknown : model.phase,
                              ),
                              const SizedBox(width: 11),
                              Flexible(
                                child: Text(
                                  caption,
                                  style: TextStyle(
                                    fontSize: 14,
                                    color: context.ink,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                            ],
                          ),
                  ),
                  if (ready && !interrupted) ...[
                    SizedBox(
                      height: (model.phase == StatusPhase.stopped || _active)
                          ? 36
                          : 16,
                    ),
                    _NetworkMap(
                      model: model,
                      onToggle: onToggle,
                      onPower: _powerAction,
                      busy: pending,
                    ),
                    if (!pending && !_changed && !_needsRepair && !_install)
                      const SizedBox(height: 48),
                  ] else if (_install && !pending && !interrupted) ...[
                    const _Beacon(),
                    const SizedBox(height: 8),
                    Text(
                      'Install a Windows service to connect your selected apps.',
                      textAlign: TextAlign.center,
                      style: TextStyle(
                        color: context.ink,
                        fontWeight: FontWeight.w600,
                        fontSize: 15,
                      ),
                    ),
                    const SizedBox(height: 6),
                    Text(
                      'To remove it, open Advanced settings → Settings → Maintenance → Uninstall.',
                      textAlign: TextAlign.center,
                      style: TextStyle(
                        color: context.muted,
                        height: 1.45,
                        fontSize: 13,
                      ),
                    ),
                    const SizedBox(height: 22),
                  ] else ...[
                    _Beacon(busy: pending),
                    if (!pending)
                      Text(
                        model.stale && model.phase != StatusPhase.readError
                            ? 'This may be out of date. Actions are paused.'
                            : sub,
                        textAlign: TextAlign.center,
                        style: TextStyle(color: context.muted),
                      ),
                    const SizedBox(height: 12),
                  ],
                  if (pending)
                    ConstrainedBox(
                      constraints: const BoxConstraints(
                        minHeight: 48,
                        maxWidth: 398,
                      ),
                      child: Row(
                        mainAxisAlignment: MainAxisAlignment.center,
                        children: [
                          Flexible(
                            child: SizedBox(
                              width: 240,
                              child: Column(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  if (model.lines.isNotEmpty) ...[
                                    Text(
                                      model.lines.last.text,
                                      textAlign: TextAlign.center,
                                      maxLines: 2,
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                    const SizedBox(height: 6),
                                  ],
                                  const LinearProgressIndicator(
                                    semanticsLabel: 'Working',
                                  ),
                                ],
                              ),
                            ),
                          ),
                          if (model.canCancel && !model.canRetry) ...[
                            const SizedBox(width: 14),
                            FilledButton(
                              onPressed: onCancel,
                              style: secondaryButton(context),
                              child: const Text('Cancel'),
                            ),
                          ],
                        ],
                      ),
                    ),
                  if (model.draftProblem.isNotEmpty) Notice(model.draftProblem),
                  if (model.error case final error?)
                    Notice(
                      error.message,
                      error: error != ActionError.cancelled,
                    ),
                  if (_problem case final message?) Notice(message),
                  if (model.readOnly)
                    const Notice(readOnlyReason, error: false),
                  if (model.readOnly ||
                      model.error != null ||
                      _problem != null ||
                      model.draftProblem.isNotEmpty)
                    const SizedBox(height: 10),
                  if (model.canRetry)
                    _MainAction('Try again', Icons.refresh_rounded, onRetry)
                  else if (!pending && !interrupted) ...[
                    if (_install || _needsRepair || _changed)
                      _MainAction(
                        _install
                            ? 'Install'
                            : _changed
                            ? 'Apply changes'
                            : 'Repair',
                        _install
                            ? Icons.download_rounded
                            : _changed
                            ? Icons.check_rounded
                            : Icons.build_outlined,
                        model.canSetup && model.setup != SetupButton.none
                            ? onSetup
                            : null,
                        key: const ValueKey('setup'),
                      ),
                  ],
                  if (model.update.isNotEmpty)
                    TextButton(
                      onPressed: onUpdate,
                      child: Text('Update available · ${model.update}'),
                    ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }

  (String, String) _copy() {
    final names = [
      for (final s in StatusService.values)
        if (model.applied.contains(s)) s.title,
    ];
    final list = names.length < 2
        ? names.join()
        : '${names.sublist(0, names.length - 1).join(', ')} and ${names.last}';
    const wait = 'This takes a few seconds.';
    return switch (model.phase) {
      StatusPhase.loading => ('Checking status', wait),
      StatusPhase.notInstalled => (
        'Not installed',
        'Install the Windows service to get started.',
      ),
      StatusPhase.repairNeeded => (
        'Repair needed',
        model.setupUnfinished
            ? 'The last setup did not finish. Click Repair to put everything '
                  'in order.'
            : 'The Windows service or routing rules are missing. Click Repair.',
      ),
      StatusPhase.stopped => (
        'Stopped',
        '$list unavailable. Click Connect to reconnect.',
      ),
      StatusPhase.running => (
        'Running',
        '$list enabled. You can close this window.',
      ),
      StatusPhase.starting => ('Starting', wait),
      StatusPhase.stopping => ('Stopping', wait),
      StatusPhase.unknown => (
        'Status unknown',
        'Some system details could not be read.',
      ),
      StatusPhase.readError => (
        'Could not read status',
        'Extract the whole VasleshKon ZIP into a new folder and start it from '
            'there. If that fails, check Protection history in Windows Security.',
      ),
    };
  }

  String? get _problem {
    final action = _install
        ? 'Install'
        : _needsRepair
        ? 'Repair'
        : 'Advanced settings → Details → Repair';
    if (model.conflicts.isNotEmpty) {
      return '${model.conflicts.join(', ')} conflicts with VasleshKon. '
          'Click $action to choose whether to stop it.';
    }
    if (model.portOwner.isNotEmpty) {
      return '${model.portOwner} is using port 443. VasleshKon needs this port. '
          'Click $action to see your options.';
    }
    return null;
  }

  Widget _serviceCard(BuildContext context, StatusService service) {
    final selected = model.selected.contains(service);
    return AnimatedContainer(
      duration: context.motion(240),
      curve: Curves.easeOutCubic,
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(16),
        color: context.panel,
        border: Border.all(
          color: selected ? accentColor.withValues(alpha: .58) : context.line,
        ),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withValues(alpha: context.dark ? .15 : .045),
            blurRadius: 16,
            offset: const Offset(0, 5),
          ),
        ],
      ),
      child: Material(
        type: MaterialType.transparency,
        borderRadius: BorderRadius.circular(15),
        clipBehavior: Clip.antiAlias,
        child: Center(
          child: SwitchListTile(
            contentPadding: const EdgeInsets.only(left: 14, right: 10),
            secondary: MediaQuery.textScalerOf(context).scale(10) > 14
                ? null
                : _ServiceIcon(service),
            title: Text(
              service.title,
              style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
            ),
            subtitle: Text(
              service.subtitle,
              style: TextStyle(fontSize: 12, color: context.muted),
            ),
            value: selected,
            onChanged: model.canSelect ? (on) => onToggle(service, on) : null,
          ),
        ),
      ),
    );
  }

  Widget _facts(BuildContext context, int columns) {
    final facts = [
      (
        'Method',
        switch (model.mode) {
          '' => '-',
          'auto' =>
            model.learnedMethod.isEmpty
                ? 'Automatic'
                : 'Automatic (${model.learnedMethod})',
          final mode => '$mode (manual)',
        },
      ),
      (
        'DNS',
        switch (model.dns) {
          DnsRoute.none => '-',
          DnsRoute.systemCloudflare => 'Cloudflare 1.1.1.1 (system)',
          DnsRoute.localRule => 'Local DNS rule',
          DnsRoute.builtIn => 'Built into proxy',
        },
      ),
      (
        'Windows service',
        switch (model.startup) {
          StartupFact.absent => '-',
          StartupFact.automatic => 'Starts automatically',
          StartupFact.manual => 'Manual connection',
          StartupFact.needsRepair => 'Repair needed',
          StartupFact.unknown => 'Unknown',
        },
      ),
      (
        'Discord bridge',
        switch (model.bridge) {
          BridgeFact.notApplicable => '-',
          BridgeFact.on => 'On',
          BridgeFact.offInSettings => 'Off in settings',
          BridgeFact.stopped => 'Stopped',
        },
      ),
    ];
    const icons = [
      Icons.route_outlined,
      Icons.dns_outlined,
      Icons.window_outlined,
      Icons.link_rounded,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (facts.any((fact) => fact.$2 != '-'))
          Container(
            padding: const EdgeInsets.symmetric(vertical: 18, horizontal: 16),
            decoration: BoxDecoration(
              color: context.panel,
              borderRadius: BorderRadius.circular(16),
              border: Border.all(color: context.line),
            ),
            child: LayoutBuilder(
              builder: (context, constraints) => Wrap(
                runSpacing: 16,
                children: [
                  for (final (i, fact) in facts.indexed)
                    SizedBox(
                      width: constraints.maxWidth / columns,
                      child: _Fact(fact.$1, fact.$2, icons[i]),
                    ),
                ],
              ),
            ),
          ),
        Padding(
          padding: const EdgeInsets.fromLTRB(2, 15, 2, 6),
          child: Wrap(
            spacing: 12,
            runSpacing: 6,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(Icons.history_rounded, size: 17, color: context.muted),
                  const SizedBox(width: 7),
                  Flexible(
                    child: Text(
                      'Latest event',
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: context.ink,
                      ),
                    ),
                  ),
                ],
              ),
              Text(
                model.latestEvent.isEmpty
                    ? 'No entries yet'
                    : model.latestEvent,
                style: TextStyle(fontSize: 13, color: context.muted),
              ),
            ],
          ),
        ),
      ],
    );
  }
}

class _Fact extends StatelessWidget {
  const _Fact(this.name, this.value, this.icon);
  final String name;
  final String value;
  final IconData icon;
  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Padding(
      padding: const EdgeInsets.only(right: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(icon, size: 16, color: context.muted),
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  name,
                  style: TextStyle(fontSize: 12.5, color: context.muted),
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text(
            value,
            style: const TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600),
          ),
        ],
      ),
    ),
  );
}

class _StatusLight extends StatelessWidget {
  const _StatusLight(this.phase);
  final StatusPhase phase;
  @override
  Widget build(BuildContext context) {
    final color = switch (phase) {
      StatusPhase.running => context.active,
      StatusPhase.readError => context.palette.error,
      StatusPhase.repairNeeded ||
      StatusPhase.starting ||
      StatusPhase.stopping => accentColor,
      _ => context.muted,
    };
    return AnimatedContainer(
      duration: context.motion(260),
      width: 11,
      height: 11,
      decoration: BoxDecoration(
        color: color,
        shape: BoxShape.circle,
        boxShadow: [
          BoxShadow(color: color.withValues(alpha: .14), spreadRadius: 5),
        ],
      ),
    );
  }
}

class _MainAction extends StatefulWidget {
  const _MainAction(this.label, this.icon, this.action, {super.key});
  final String label;
  final IconData icon;
  final VoidCallback? action;
  @override
  State<_MainAction> createState() => _MainActionState();
}

class _MainActionState extends State<_MainAction> {
  bool hover = false, down = false;
  @override
  Widget build(BuildContext context) {
    final enabled = widget.action != null;
    const color = accentColor;
    final over = enabled && hover;
    final speed = context.motion(175);
    return MouseRegion(
      cursor: enabled ? SystemMouseCursors.click : SystemMouseCursors.basic,
      onEnter: (_) => setState(() => hover = true),
      onExit: (_) => setState(() {
        hover = false;
        down = false;
      }),
      child: Listener(
        onPointerDown: (_) => setState(() => down = true),
        onPointerCancel: (_) => setState(() => down = false),
        onPointerUp: (_) => setState(() => down = false),
        child: TweenAnimationBuilder<double>(
          tween: Tween(
            end: !enabled
                ? 1
                : down
                ? 0.98
                : over
                ? 1.018
                : 1,
          ),
          builder: (_, scale, child) => Transform.scale(
            scale: scale,
            transformHitTests: false,
            child: child,
          ),
          duration: speed,
          curve: Curves.easeOutCubic,
          child: AnimatedContainer(
            duration: speed,
            curve: Curves.easeOutCubic,
            width: 278,
            decoration: BoxDecoration(
              color: enabled ? color : context.panel,
              gradient: enabled
                  ? LinearGradient(
                      colors: [
                        Color.lerp(color, Colors.white, over ? 0.21 : .11)!,
                        color,
                      ],
                    )
                  : null,
              borderRadius: BorderRadius.circular(17),
              boxShadow: enabled
                  ? [
                      BoxShadow(
                        color: color.withValues(alpha: over ? 0.38 : .16),
                        blurRadius: over ? 27 : 16,
                        offset: const Offset(0, 6),
                      ),
                    ]
                  : [],
            ),
            child: Stack(
              alignment: Alignment.center,
              children: [
                SizedBox(
                  width: double.infinity,
                  child: FilledButton(
                    style: FilledButton.styleFrom(
                      enabledMouseCursor: SystemMouseCursors.click,
                      disabledMouseCursor: SystemMouseCursors.basic,
                      overlayColor: Colors.transparent,
                      splashFactory: NoSplash.splashFactory,
                      backgroundColor: Colors.transparent,
                      foregroundColor: Colors.white,
                      minimumSize: const Size(0, 56),
                      padding: const EdgeInsets.symmetric(
                        horizontal: 46,
                        vertical: 13,
                      ),
                      textStyle: const TextStyle(
                        fontFamily: headingFont,
                        fontSize: 18,
                        fontWeight: FontWeight.w700,
                      ),
                      shape: RoundedRectangleBorder(
                        borderRadius: BorderRadius.circular(17),
                      ),
                    ),
                    onPressed: widget.action,
                    child: Text(widget.label, textAlign: TextAlign.center),
                  ),
                ),
                Positioned(
                  left: 22,
                  child: IgnorePointer(
                    child: AnimatedRotation(
                      turns: over ? 0.035 : 0,
                      curve: Curves.easeOutCubic,
                      duration: speed,
                      child: Icon(
                        widget.icon,
                        size: 23,
                        color: enabled ? Colors.white : context.muted,
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
