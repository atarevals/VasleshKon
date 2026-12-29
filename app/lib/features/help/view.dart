import 'package:material_ui/material_ui.dart';

import '../../ui/shell.dart';
import '../../ui/theme.dart';

const _questions = [
  (
    'Discord is stuck on "Checking for updates"',
    'If Status does not say Running, click Start. Otherwise, run a connection '
        'test to save a working method. If Discord is still stuck, go to '
        'Settings > Maintenance and click Repair Discord.',
  ),
  (
    'I cannot connect on Vodafone',
    'Select Automatic and open Settings > General. Enable the Discord update '
        'bridge and run a connection test. Then go to Settings > Maintenance '
        'and click Repair Discord. If that fails, click Report an issue to '
        'share your test results.',
  ),
  (
    'My antivirus flags a file or setup stops halfway',
    'Keep your antivirus on. Note the alert and file name, then download '
        'VasleshKon again from our GitHub page. If setup still stops, open '
        'Connection test and click Check Windows. See Troubleshooting for '
        'details.',
  ),
  (
    'I used GoodbyeDPI, zapret or SplitWire',
    'These tools can conflict. Uninstall the other tool, open VasleshKon and '
        'click Repair.',
  ),
  (
    'Roblox will not open',
    'Close Roblox completely in Task Manager and reopen it. Check that Roblox '
        'is enabled on the Status page.',
  ),
  (
    'I cannot connect in a browser',
    'Turn off "Secure DNS" in your browser settings and restart the browser.',
  ),
  (
    'I moved the VasleshKon folder',
    'The installed app has its own copy, so you can move or delete the folder '
        'you extracted.',
  ),
];

@immutable
class HelpViewModel {
  const HelpViewModel({this.available = false, this.error = ''});

  /// Whether links can be opened. The answers are always readable.
  final bool available;
  final String error;
}

class HelpView extends StatelessWidget {
  const HelpView({
    super.key,
    required this.model,
    required this.onRepository,
    required this.onAsk,
  });

  final HelpViewModel model;
  final VoidCallback onRepository;
  final VoidCallback onAsk;

  @override
  Widget build(BuildContext context) => PageBody(
    children: [
      PageHeader(
        title: 'What’s going wrong?',
        actions: [
          FilledButton(
            style: secondaryButton(context),
            onPressed: model.available ? onRepository : null,
            child: const Text('View on GitHub'),
          ),
          FilledButton(
            style: secondaryButton(context),
            onPressed: model.available ? onAsk : null,
            child: const Text('Ask a question or report an issue'),
          ),
        ],
      ),
      const SizedBox(height: 10),
      if (!model.available) const Notice(notAvailable, error: false),
      if (model.error.isNotEmpty) Notice(model.error),
      for (final (i, (question, answer)) in _questions.indexed)
        ExpansionTile(
          initiallyExpanded: i == 0,
          tilePadding: EdgeInsets.zero,
          childrenPadding: const EdgeInsets.only(right: 40, bottom: 16),
          expandedCrossAxisAlignment: CrossAxisAlignment.start,
          // A short answer would otherwise sit in the middle.
          expandedAlignment: Alignment.centerLeft,
          shape: Border(bottom: BorderSide(color: context.line)),
          collapsedShape: Border(bottom: BorderSide(color: context.line)),
          textColor: context.ink,
          iconColor: context.orangeInk,
          title: Text(
            question,
            style: const TextStyle(fontSize: 15, fontWeight: FontWeight.w600),
          ),
          children: [
            Text(answer, style: TextStyle(fontSize: 13, color: context.muted)),
          ],
        ),
    ],
  );
}
