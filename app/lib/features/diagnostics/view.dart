import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';

enum DiagnosticsAction { start, cancel, copy, report, discord }

@immutable
class DiagnosticsViewModel {
  const DiagnosticsViewModel({
    this.available = false,
    this.running = false,
    this.hasRun = false,
    this.canStart = false,
    this.canCancel = false,
    this.canCopy = false,
    this.canReport = false,
    this.canDiscord = false,
    this.cancelled = false,
    this.rows = const [],
    this.hint = '',
    this.error = '',
  });

  final bool available;
  final bool running;
  final bool hasRun;
  final bool canStart;
  final bool canCancel;

  final bool canCopy;
  final bool canReport;
  final bool canDiscord;
  final bool cancelled;
  final List<Entry> rows;

  /// Replaces the standing advice, for example after copying.
  final String hint;
  final String error;
}

class DiagnosticsView extends StatelessWidget {
  const DiagnosticsView({
    super.key,
    required this.model,
    required this.onAction,
  });

  final DiagnosticsViewModel model;
  final void Function(DiagnosticsAction action) onAction;

  @override
  Widget build(BuildContext context) {
    VoidCallback? press(DiagnosticsAction action, bool allowed) =>
        model.available && allowed ? () => onAction(action) : null;

    return PageBody(
      children: [
        PageHeader(
          title: 'What works on your network?',
          subtitle:
              'Tests every method and saves the best one. '
              'This takes 10–15 seconds.',
          actions: [
            if (model.canCancel)
              FilledButton(
                style: secondaryButton(context),
                onPressed: press(DiagnosticsAction.cancel, true),
                child: const Text('Cancel'),
              ),
            FilledButton(
              onPressed: press(
                DiagnosticsAction.start,
                model.canStart && !model.running,
              ),
              child: Text(
                model.running
                    ? 'Testing...'
                    : model.hasRun
                    ? 'Try again'
                    : 'Start test',
              ),
            ),
          ],
        ),
        const SizedBox(height: 18),
        if (!model.available) ...[
          const Notice(notAvailable, error: false),
          const SizedBox(height: 14),
        ],
        if (model.cancelled) ...[
          const Notice('The operation was cancelled.', error: false),
          const SizedBox(height: 14),
        ],
        if (model.error.isNotEmpty) ...[
          Notice(model.error),
          const SizedBox(height: 14),
        ],
        if (model.running)
          const LinearProgressIndicator(semanticsLabel: 'Testing'),
        Panel(
          children: [
            if (model.rows.isEmpty)
              Text(
                'Run a test if a service is slow, fails to open or you changed '
                'providers. Results will appear here.',
                style: TextStyle(fontSize: 13, color: context.muted),
              ),
            for (final row in model.rows) EntryRow(row),
          ],
        ),
        const SizedBox(height: 16),
        Wrap(
          spacing: 10,
          runSpacing: 10,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [
            FilledButton(
              style: secondaryButton(context),
              onPressed: press(DiagnosticsAction.copy, model.canCopy),
              child: const Text('Copy report'),
            ),
            FilledButton(
              style: secondaryButton(context),
              onPressed: press(DiagnosticsAction.report, model.canReport),
              child: const Text('Report an issue'),
            ),
            FilledButton(
              style: secondaryButton(context),
              onPressed: press(DiagnosticsAction.discord, model.canDiscord),
              child: const Text('Discord diagnostics'),
            ),
            Semantics(
              liveRegion: true,
              child: Text(
                model.hint.isEmpty
                    ? 'If Discord gets stuck, check the last five minutes of '
                          'activity.'
                    : model.hint,
                style: TextStyle(fontSize: 13, color: context.muted),
              ),
            ),
          ],
        ),
      ],
    );
  }
}
