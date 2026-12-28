import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';
import '../status/view.dart';

enum SettingsSwitch {
  bridge(
    'Discord update bridge',
    'Connects the updater over TLS 1.3 on this PC. Keep this on if Discord '
        'gets stuck updating.',
  ),
  tray('Auto start', 'Show only the tray icon when you sign in to Windows.'),
  autoConnect(
    'Auto connect',
    'Connect when Windows starts, even if Auto start is off.',
  ),
  problemsOnlyLog(
    'Log issues only',
    'Skip successful connections. Leave this off if you plan to report a '
        'problem.',
  );

  const SettingsSwitch(this.title, this.description);

  final String title;
  final String description;
}

enum SettingsAction {
  systemDns,
  fixDiscord,
  clearLog,
  restoreDefaults,
  uninstall,
  apply,
}

enum SettingsHint {
  none(''),
  notInstalled('Install to apply your choices.'),
  portable('Connect to use your choices.'),
  repairFirst('Repair from the Status page to apply your choices.'),
  unsaved('You have unsaved changes.'),
  applied('All settings applied.');

  const SettingsHint(this.text);

  final String text;
}

const _dnsChoices = [
  (
    'auto',
    'Automatic',
    'Try Cloudflare first, then other available servers (recommended).',
  ),
  ('cloudflare', 'Cloudflare', '1.1.1.1 · encrypted'),
  ('google', 'Google', '8.8.8.8 · encrypted'),
  ('adguard', 'AdGuard', '94.140.14.140 · encrypted'),
  ('quad9', 'Quad9', '9.9.9.10 · port 9953, unencrypted fallback'),
];

const _methods = [
  (
    'auto',
    'Automatic (recommended)',
    'Finds a method that works on your network.',
  ),
  (
    'splitsni',
    'splitsni',
    'Works with Cloudflare and Google Cloud using three TCP segments.',
  ),
  (
    'split2',
    'split2',
    'Sends the first two bytes separately (Zapret multisplit).',
  ),
  (
    'tlsrec',
    'tlsrec',
    'Splits the hostname across two TLS records (Vodafone Net AS15924).',
  ),
  (
    'tlsrecmid',
    'tlsrecmid',
    'Splits the hostname in half across two TLS records.',
  ),
  ('tlsrec2', 'tlsrec2', 'Splits ClientHello into two TLS records at byte 5.'),
  ('oob2', 'oob2', 'Fast and compatible with Kaspersky (ByeDPI -o1).'),
  ('oob', 'oob', 'Sends OOB data at the start of the hostname (ByeDPI -o1+s).'),
  ('oobmid', 'oobmid', 'Sends OOB data halfway through the hostname.'),
  (
    'oobdis',
    'oobdis',
    'Vodafone profile with OOB and two reordered bytes (-o1+s -d3+s).',
  ),
  ('disoob', 'disoob', 'Reorders OOB data for Vodafone (ByeDPI -q1).'),
  (
    'disoobsni',
    'disoobsni',
    'Reorders OOB data at the hostname for Vodafone (ByeDPI -q1+s).',
  ),
  (
    'splitdis',
    'splitdis',
    'Splits off one byte and reorders data at the hostname (-s1 -d2+s).',
  ),
  (
    'oobtls',
    'oobtls',
    'Combines two TLS records with OOB (--tlsrec 1+s --oob 1+s).',
  ),
  ('disordersni', 'disordersni', 'Reorders the first part of the hostname.'),
  ('disordertls', 'disordertls', 'Sends two TLS records in reverse order.'),
  ('disorder', 'disorder', 'Reverses the first two bytes of the packet.'),
  ('recfrag', 'recfrag', 'Splits the hostname into tiny fragments.'),
  ('multi', 'multi', 'Spreads the hostname across several TLS records.'),
  ('frag', 'frag', 'Slowest option. Try this last.'),
];

/// The offered ids, for checking them against the engine's lists.
final dnsIds = [for (final (id, _, _) in _dnsChoices) id];
final methodIds = [for (final (id, _, _) in _methods) id];

@immutable
class SettingsViewModel {
  const SettingsViewModel({
    this.available = false,
    this.busy = false,
    this.on = const {},
    this.dns = '',
    this.method = '',
    this.systemDnsCloudflare,
    this.hint = SettingsHint.none,
    this.canApply = false,
    this.canFixDiscord = false,
    this.canUninstall = false,
    this.version = '',
    this.error = '',
    this.dnsChoices = const [],
    this.methods = const [],
    this.setup = SetupButton.none,
    this.problem = '',
    this.restartsDiscord = false,
    this.readOnly = false,
    this.canSystemDns = false,
    this.canClearLog = false,
    this.canRestore = false,
    this.portable = false,
  });

  final bool available;
  final bool busy;

  /// The switches that are on in the draft.
  final Set<SettingsSwitch> on;

  /// Keys of the selected DNS server and method. Empty selects nothing.
  final String dns;
  final String method;

  /// Null while unknown.
  final bool? systemDnsCloudflare;
  final SettingsHint hint;
  final bool canApply;
  final bool canFixDiscord;
  final bool canUninstall;
  final String version;
  final String error;

  /// Ids from the engine's catalog, in display order.
  final List<String> dnsChoices;
  final List<String> methods;

  /// What the footer button would do.
  final SetupButton setup;

  /// Why the choices cannot be applied.
  final String problem;
  final bool restartsDiscord;

  /// This version cannot change the computer.
  final bool readOnly;
  final bool canSystemDns;
  final bool canClearLog;
  final bool canRestore;

  /// Has no start with Windows and nothing to uninstall.
  final bool portable;
}

enum _Tab {
  general('General'),
  dns('DNS'),
  method('Method'),
  maintenance('Maintenance');

  const _Tab(this.title);

  final String title;
}

class SettingsView extends StatefulWidget {
  const SettingsView({
    super.key,
    required this.model,
    required this.onSwitch,
    required this.onDns,
    required this.onMethod,
    required this.onAction,
  });

  final SettingsViewModel model;
  final void Function(SettingsSwitch setting, bool on) onSwitch;
  final void Function(String key) onDns;
  final void Function(String key) onMethod;
  final void Function(SettingsAction action) onAction;

  @override
  State<SettingsView> createState() => _SettingsViewState();
}

class _SettingsViewState extends State<SettingsView> {
  _Tab _tab = _Tab.general;

  SettingsViewModel get _model => widget.model;
  bool get _enabled => _model.available && !_model.busy;

  VoidCallback? _press(SettingsAction action, [bool allowed = true]) =>
      _enabled && allowed ? () => widget.onAction(action) : null;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, constraints) {
      // The tab column needs room that large text does not leave.
      final wide =
          constraints.maxWidth >= 620 &&
          constraints.maxHeight >= 390 &&
          MediaQuery.textScalerOf(context).scale(10) <= 13;
      final version = [
        if (_model.version.isNotEmpty)
          Padding(
            padding: const EdgeInsets.all(14),
            child: Text(
              _model.version,
              style: TextStyle(fontSize: 12.5, color: context.muted),
            ),
          ),
      ];
      final tabs = Wrap(
        direction: wide ? Axis.vertical : Axis.horizontal,
        spacing: 6,
        runSpacing: 6,
        children: [
          for (final tab in _Tab.values)
            ChoiceChip(
              label: Text(tab.title),
              selected: tab == _tab,
              showCheckmark: false,
              onSelected: (_) => setState(() => _tab = tab),
            ),
        ],
      );
      final content = SingleChildScrollView(
        // A new tab starts at its top.
        key: ValueKey(_tab),
        padding: EdgeInsets.all(wide ? 0 : 16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (!wide) ...[tabs, const SizedBox(height: 14)],
            if (!_model.available) ...[
              const Notice(notAvailable, error: false),
              const SizedBox(height: 14),
            ],
            if (_model.error.isNotEmpty) ...[
              Notice(_model.error),
              const SizedBox(height: 14),
            ],
            if (_model.readOnly) ...[
              const Notice(readOnlyReason, error: false),
              const SizedBox(height: 14),
            ],
            if (_model.restartsDiscord) ...[
              const Notice('Applying this will restart Discord.', error: false),
              const SizedBox(height: 14),
            ],
            if (_model.busy)
              const LinearProgressIndicator(semanticsLabel: 'Working'),
            ...switch (_tab) {
              _Tab.general => _general(),
              _Tab.dns => _dns(),
              _Tab.method => _method(),
              _Tab.maintenance => _maintenance(),
            },
            if (!wide) ...version,
          ],
        ),
      );
      final body = Column(
        children: [
          Expanded(child: content),
          Padding(
            padding: wide
                ? const EdgeInsets.only(top: 16)
                : const EdgeInsets.fromLTRB(16, 8, 16, 8),
            child: _footer(),
          ),
        ],
      );
      if (!wide) return body;
      // Without groups Tab would zigzag between the two columns.
      return Padding(
        padding: const EdgeInsets.all(32),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            SizedBox(
              width: 164,
              child: FocusTraversalGroup(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [tabs, const Spacer(), ...version],
                ),
              ),
            ),
            const SizedBox(width: 32),
            Expanded(child: FocusTraversalGroup(child: body)),
          ],
        ),
      );
    },
  );

  Widget _footer() => Row(
    children: [
      Expanded(
        child: Semantics(
          liveRegion: true,
          child: Text(
            _model.problem.isEmpty ? _model.hint.text : _model.problem,
            style: TextStyle(
              fontSize: 13,
              color: _model.problem.isEmpty
                  ? context.muted
                  : context.palette.error,
            ),
          ),
        ),
      ),
      const SizedBox(width: 14),
      FilledButton(
        onPressed: _press(SettingsAction.apply, _model.canApply),
        // Repair lives on the Status page.
        child: Text(_model.setup == SetupButton.install ? 'Install' : 'Apply'),
      ),
    ],
  );

  List<Widget> _general() => [
    for (final setting in SettingsSwitch.values)
      if (!_model.portable ||
          (setting != SettingsSwitch.tray &&
              setting != SettingsSwitch.autoConnect))
        SwitchListTile(
          contentPadding: EdgeInsets.zero,
          shape: Border(bottom: BorderSide(color: context.line)),
          title: Text(setting.title, style: _titleStyle),
          subtitle: Text(
            setting.description,
            style: _descriptionStyle(context),
          ),
          value: _model.on.contains(setting),
          onChanged: _enabled ? (on) => widget.onSwitch(setting, on) : null,
        ),
  ];

  Widget _choices(
    List<String> ids,
    List<(String, String, String)> copy,
    String selected,
    void Function(String id) onSelected,
  ) {
    if (ids.isEmpty) {
      // Before the catalog arrives there is nothing to claim.
      if (!_model.available) return const SizedBox.shrink();
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 14),
        child: Text(
          'No choices are available.',
          style: _descriptionStyle(context),
        ),
      );
    }
    return RadioGroup<String>(
      groupValue: selected,
      onChanged: (id) => onSelected(id!),
      child: Column(
        children: [
          for (final id in ids)
            RadioListTile<String>(
              contentPadding: EdgeInsets.zero,
              value: id,
              enabled: _enabled,
              title: Text(_copy(copy, id).$2, style: _titleStyle),
              subtitle: Text(
                _copy(copy, id).$3,
                style: _descriptionStyle(context),
              ),
            ),
        ],
      ),
    );
  }

  // An id this build has no words for still shows under its own name.
  static (String, String, String) _copy(
    List<(String, String, String)> copy,
    String id,
  ) => copy.firstWhere((c) => c.$1 == id, orElse: () => (id, id, ''));

  List<Widget> _dns() {
    final cloudflare = _model.systemDnsCloudflare;
    return [
      const Text('Preferred DNS for VasleshKon', style: _titleStyle),
      Text(
        'Only applies to selected services. If your preferred server does not '
        'respond, the app tries the others.',
        style: _descriptionStyle(context),
      ),
      _choices(_model.dnsChoices, _dnsChoices, _model.dns, widget.onDns),
      _ActionRow(
        title: 'System DNS (Cloudflare 1.1.1.1)',
        description: switch (cloudflare) {
          true => 'On – Cloudflare DNS (1.1.1.1)',
          false => 'Off – using current network settings',
          null => _model.available ? 'Checking status...' : notAvailable,
        },
        button: cloudflare == true ? 'Use automatic DNS' : 'Use Cloudflare',
        onPressed: _press(SettingsAction.systemDns, _model.canSystemDns),
      ),
    ];
  }

  List<Widget> _method() => [
    const Text('Connection method', style: _titleStyle),
    Text(
      'Keep Automatic selected unless you’re troubleshooting.',
      style: _descriptionStyle(context),
    ),
    _choices(_model.methods, _methods, _model.method, widget.onMethod),
  ];

  List<Widget> _maintenance() => [
    _ActionRow(
      title: 'Repair Discord',
      description: 'Restores the update settings and restarts Discord.',
      button: 'Repair',
      onPressed: _press(SettingsAction.fixDiscord, _model.canFixDiscord),
    ),
    _ActionRow(
      title: 'Clear log',
      description: 'Deletes your connection history and keeps your settings.',
      button: 'Clear',
      onPressed: _press(SettingsAction.clearLog, _model.canClearLog),
    ),
    _ActionRow(
      title: 'Default settings',
      description:
          'Restores the recommended settings. Click Apply to save them.',
      button: 'Restore',
      onPressed: _press(SettingsAction.restoreDefaults, _model.canRestore),
    ),
    if (!_model.portable)
      _ActionRow(
        title: 'Uninstall VasleshKon',
        description:
            'Removes the service and restores routing and Discord settings.',
        button: 'Uninstall',
        danger: true,
        onPressed: _press(SettingsAction.uninstall, _model.canUninstall),
      ),
  ];
}

const _titleStyle = TextStyle(fontSize: 15, fontWeight: FontWeight.w600);
TextStyle _descriptionStyle(BuildContext context) =>
    TextStyle(fontSize: 13, color: context.muted);

class _ActionRow extends StatelessWidget {
  const _ActionRow({
    required this.title,
    required this.description,
    required this.button,
    required this.onPressed,
    this.danger = false,
  });

  final String title;
  final String description;
  final String button;
  final VoidCallback? onPressed;
  final bool danger;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Container(
      width: double.infinity,
      padding: const EdgeInsets.symmetric(vertical: 14),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: context.line)),
      ),
      // The button drops below the text when both do not fit.
      child: Wrap(
        alignment: WrapAlignment.spaceBetween,
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 16,
        runSpacing: 10,
        children: [
          Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(title, style: _titleStyle),
              Text(description, style: _descriptionStyle(context)),
            ],
          ),
          FilledButton(
            style: danger ? dangerButton(context) : secondaryButton(context),
            onPressed: onPressed,
            child: Text(button),
          ),
        ],
      ),
    ),
  );
}
