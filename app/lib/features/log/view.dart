import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';

@immutable
class LogViewModel {
  const LogViewModel({
    this.available = false,
    this.busy = false,
    this.issuesOnly = false,
    this.entries = const [],
    this.summary = '',
    this.copied = false,
    this.error = '',
  });

  final bool available;
  final bool busy;
  final bool issuesOnly;

  /// Already filtered.
  final List<Entry> entries;

  /// The engine's sentence about the recent entries.
  final String summary;
  final bool copied;
  final String error;
}

class LogView extends StatefulWidget {
  const LogView({
    super.key,
    required this.model,
    required this.onFilter,
    required this.onCopy,
    required this.onRefresh,
  });

  final LogViewModel model;
  final VoidCallback onFilter;
  final VoidCallback onCopy;
  final VoidCallback onRefresh;

  @override
  State<LogView> createState() => _LogViewState();
}

class _LogViewState extends State<LogView> {
  final _scroll = ScrollController();

  LogViewModel get model => widget.model;

  // Someone reading the newest entries keeps seeing the newest entries.
  @override
  void didUpdateWidget(LogView oldWidget) {
    super.didUpdateWidget(oldWidget);
    if (!_scroll.hasClients) return;
    final position = _scroll.position;
    final end = position.maxScrollExtent;
    if (end <= 0 || position.pixels < end - 30) return;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (_scroll.hasClients) _scroll.jumpTo(_scroll.position.maxScrollExtent);
    });
  }

  @override
  void dispose() {
    _scroll.dispose();
    super.dispose();
  }

  String get _summary {
    if (!model.available || model.busy || model.error.isNotEmpty) return '';
    return model.copied ? 'Recent entries copied.' : model.summary;
  }

  @override
  Widget build(BuildContext context) {
    final enabled = model.available && !model.busy;
    return PageBody(
      controller: _scroll,
      children: [
        PageHeader(
          title: 'Log',
          subtitle: _summary,
          actions: [
            FilledButton(
              style: secondaryButton(context),
              onPressed: enabled ? widget.onFilter : null,
              child: Text(model.issuesOnly ? 'Show all' : 'Show issues only'),
            ),
            FilledButton(
              style: secondaryButton(context),
              onPressed: enabled ? widget.onCopy : null,
              child: const Text('Copy'),
            ),
            FilledButton(
              style: secondaryButton(context),
              onPressed: enabled ? widget.onRefresh : null,
              child: const Text('Refresh'),
            ),
          ],
        ),
        const SizedBox(height: 18),
        if (!model.available) ...[
          const Notice(notAvailable, error: false),
          const SizedBox(height: 14),
        ],
        if (model.error.isNotEmpty) ...[
          Notice(model.error),
          const SizedBox(height: 14),
        ],
        if (model.busy)
          const LinearProgressIndicator(semanticsLabel: 'Reading the log'),
        Panel(
          children: [
            if (model.entries.isEmpty && !model.busy)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 36),
                child: Column(
                  children: [
                    Icon(
                      Icons.receipt_long_outlined,
                      size: 32,
                      color: context.muted,
                    ),
                    const SizedBox(height: 10),
                    Text(
                      model.issuesOnly
                          ? 'No issues to show'
                          : 'No activity yet',
                      style: TextStyle(color: context.muted),
                    ),
                  ],
                ),
              ),
            for (final entry in model.entries) EntryRow(entry),
          ],
        ),
      ],
    );
  }
}
