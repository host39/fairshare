import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';
import 'package:qr_flutter/qr_flutter.dart';

import 'package:splitspends/core/utils/dates.dart';
import 'package:splitspends/core/utils/share.dart';
import 'package:splitspends/core/widgets/states.dart';

/// An invite link with its QR code, to copy or share.
class LinkCard extends StatelessWidget {
  const LinkCard({
    super.key,
    required this.url,
    required this.group,
    this.expiresAt,
  });

  final String url;
  final DateTime? expiresAt;

  /// The group's name, for the message that is shared.
  final String group;

  Future<void> _copy(BuildContext context) async {
    await Clipboard.setData(ClipboardData(text: url));
    if (context.mounted) showMessage(context, 'Invite link copied');
  }

  Future<void> _share(BuildContext context) async {
    final how = await shareText(
      'Join “$group” on Split Spends to share expenses: $url',
      title: 'Join $group',
    );
    if (context.mounted && how == Shared.clipboard) {
      showMessage(context, 'Invite copied. Paste it into a message.');
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final qr = Container(
      key: const Key('invite-qr'),
      padding: const EdgeInsets.all(10),
      decoration: BoxDecoration(
        color: Colors.white,
        borderRadius: BorderRadius.circular(12),
      ),
      child: QrImageView(
        data: url,
        size: 168,
        padding: EdgeInsets.zero,
        backgroundColor: Colors.white,
        semanticsLabel: 'QR code for the invite link',
      ),
    );
    final details = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      mainAxisSize: MainAxisSize.min,
      children: [
        Text('Your invite link', style: text.titleSmall),
        const SizedBox(height: 6),
        SelectableText(
          url,
          key: const Key('invite-url'),
          style: text.bodySmall?.copyWith(fontFamily: 'monospace'),
        ),
        if (expiresAt != null) ...[
          const SizedBox(height: 6),
          Text('Expires ${Dates.short(expiresAt!)}', style: text.bodySmall),
        ],
        const SizedBox(height: 12),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            FilledButton.icon(
              key: const Key('invite-copy'),
              onPressed: () => _copy(context),
              icon: const Icon(Icons.copy_rounded, size: 18),
              label: const Text('Copy'),
            ),
            OutlinedButton.icon(
              key: const Key('invite-share'),
              onPressed: () => _share(context),
              icon: const Icon(Icons.share_rounded, size: 18),
              label: const Text('Share'),
            ),
          ],
        ),
      ],
    );
    return Card(
      margin: const EdgeInsets.fromLTRB(16, 4, 16, 12),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: LayoutBuilder(
          builder: (context, constraints) => constraints.maxWidth >= 480
              ? Row(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    qr,
                    const SizedBox(width: 20),
                    Expanded(child: details),
                  ],
                )
              : Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Center(child: qr),
                    const SizedBox(height: 16),
                    details,
                  ],
                ),
        ),
      ),
    );
  }
}
