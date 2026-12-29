import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';

enum DiagnosticsAction {
  start,
  cancel,
  copy,
  report,
  discord,
  check,
  copyDebug,
  export,
}

/// The system check, which has its own results below those of the test.
@immutable
class CheckViewModel {
  const CheckViewModel({
    this.running = false,
    this.hasRun = false,
    this.canCancel = false,
    this.canReport = false,
    this.cancelled = false,
    this.rows = const [],
    this.hint = '',
    this.error = '',
  });

  final bool running;
  final bool hasRun;
  final bool canCancel;
  final bool canReport;
  final bool cancelled;
  final List<Entry> rows;

  /// Replaces the standing advice, for example after copying.
  final String hint;
  final String error;
}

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
    this.check = const CheckViewModel(),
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
  final CheckViewModel check;
}

class DiagnosticsView extends StatelessWidget {
  const DiagnosticsView({
    super.key,
    required this.model,
    required this.onAction,
    this.checkKey,
  });

  final DiagnosticsViewModel model;
  final void Function(DiagnosticsAction action) onAction;

  /// Where the system check starts, for scrolling to it.
  final Key? checkKey;

  VoidCallback? _press(DiagnosticsAction action, bool allowed) =>
      model.available && allowed ? () => onAction(action) : null;

  @override
  Widget build(BuildContext context) {
    final check = model.check;
    final canStart = model.canStart && !model.running && !check.running;

    return PageBody(
      children: [
        PageHeader(
          title: 'What works on your network?',
          subtitle:
              'Tests every method and saves the best one. '
              'This takes 10–15 seconds.',
          actions: [
            if (model.canCancel) _cancel(context),
            FilledButton(
              onPressed: _press(DiagnosticsAction.start, canStart),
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
        ..._results(
          context,
          running: model.running ? 'Testing' : '',
          cancelled: model.cancelled,
          error: model.error,
          rows: model.rows,
          empty:
              'Run a test if a service is slow, fails to open or you changed '
              'providers. Results will appear here.',
        ),
        const SizedBox(height: 16),
        _buttons(
          context,
          [
            (DiagnosticsAction.copy, 'Copy report', model.canCopy),
            (DiagnosticsAction.report, 'Report an issue', model.canReport),
            (
              DiagnosticsAction.discord,
              'Discord diagnostics',
              model.canDiscord,
            ),
          ],
          model.hint.isEmpty
              ? 'If Discord gets stuck, check the last five minutes of '
                    'activity.'
              : model.hint,
        ),
        const SizedBox(height: 40),
        PageHeader(
          key: checkKey,
          title: 'Is Windows ready?',
          subtitle:
              'Checks Windows and the installation, and changes nothing. '
              'This also works after a failed setup.',
          actions: [
            if (check.canCancel) _cancel(context),
            FilledButton(
              onPressed: _press(DiagnosticsAction.check, canStart),
              child: Text(
                check.running
                    ? 'Checking...'
                    : check.hasRun
                    ? 'Check again'
                    : 'Check Windows',
              ),
            ),
          ],
        ),
        const SizedBox(height: 18),
        ..._results(
          context,
          running: check.running ? 'Checking' : '',
          cancelled: check.cancelled,
          error: check.error,
          rows: check.rows,
          empty: 'Run this check if setup fails or VasleshKon does not start.',
        ),
        const SizedBox(height: 16),
        _buttons(
          context,
          [
            (DiagnosticsAction.copyDebug, 'Copy debug report', check.canReport),
            (DiagnosticsAction.export, 'Export report', check.canReport),
          ],
          check.hint.isEmpty
              ? 'The report hides personal data and stays on this PC until you '
                    'share it.'
              : check.hint,
        ),
      ],
    );
  }

  Widget _cancel(BuildContext context) => FilledButton(
    style: secondaryButton(context),
    onPressed: _press(DiagnosticsAction.cancel, true),
    child: const Text('Cancel'),
  );

  /// [running] names the work for the progress bar, or is empty.
  List<Widget> _results(
    BuildContext context, {
    required String running,
    required bool cancelled,
    required String error,
    required List<Entry> rows,
    required String empty,
  }) => [
    if (cancelled) ...[
      const Notice('The operation was cancelled.', error: false),
      const SizedBox(height: 14),
    ],
    if (error.isNotEmpty) ...[Notice(error), const SizedBox(height: 14)],
    if (running.isNotEmpty) LinearProgressIndicator(semanticsLabel: running),
    Panel(
      children: [
        if (rows.isEmpty)
          Text(empty, style: TextStyle(fontSize: 13, color: context.muted)),
        for (final row in rows) EntryRow(row),
      ],
    ),
  ];

  Widget _buttons(
    BuildContext context,
    List<(DiagnosticsAction, String, bool)> buttons,
    String hint,
  ) => Wrap(
    spacing: 10,
    runSpacing: 10,
    crossAxisAlignment: WrapCrossAlignment.center,
    children: [
      for (final (action, label, allowed) in buttons)
        FilledButton(
          style: secondaryButton(context),
          onPressed: _press(action, allowed),
          child: Text(label),
        ),
      Semantics(
        liveRegion: true,
        child: Text(
          hint,
          style: TextStyle(fontSize: 13, color: context.muted),
        ),
      ),
    ],
  );
}
