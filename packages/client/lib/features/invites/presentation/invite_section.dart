import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/features/invites/data/providers.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/utils/dates.dart';
import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/groups/domain/group.dart';
import 'package:splitspends/features/invites/domain/invite.dart';
import 'package:splitspends/features/invites/presentation/link_card.dart';
import 'package:splitspends/features/invites/presentation/providers.dart';

/// "Invite with a link" in group settings: create a link with a QR code,
/// copy or share it, and revoke active links.
class InviteSection extends ConsumerStatefulWidget {
  const InviteSection({super.key, required this.group});

  final Group group;

  @override
  ConsumerState<InviteSection> createState() => _InviteSectionState();
}

class _InviteSectionState extends ConsumerState<InviteSection> {
  Invite? _created;
  bool _busy = false;

  String get _groupId => widget.group.id;

  Future<void> _create() async {
    setState(() => _busy = true);
    await runChange(context, (container) async {
      final invite = await container
          .read(invitesRepositoryProvider)
          .create(_groupId);
      container.invalidate(groupInvitesProvider(_groupId));
      if (mounted) setState(() => _created = invite);
    });
    if (mounted) setState(() => _busy = false);
  }

  Future<void> _revoke(Invite invite) async {
    final ok = await confirm(
      context,
      title: 'Revoke this link?',
      message:
          'People who have it can no longer join. Members stay in the group.',
      action: 'Revoke',
    );
    if (!ok || !mounted) return;
    final revoked = await runChange(context, (container) async {
      await container
          .read(invitesRepositoryProvider)
          .revoke(_groupId, invite.id);
      container.invalidate(groupInvitesProvider(_groupId));
    }, done: 'Link revoked');
    if (revoked && mounted && _created?.id == invite.id) {
      setState(() => _created = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    if (ref.watch(appModeProvider) != AppMode.connected) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: const [
          SectionHeader('Invite with a link'),
          ListTile(
            leading: Icon(Icons.link_off_rounded),
            title: Text('Invite links need a server'),
            subtitle: Text(
              'On this device only, add people by name instead. Connect to '
              'a server to share a link or QR code.',
            ),
          ),
        ],
      );
    }
    final invites = ref.watch(groupInvitesProvider(_groupId));
    final created = _created;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionHeader('Invite with a link'),
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 0, 20, 8),
          child: Text(
            'Anyone with the link can join this group for 14 days. Scanning '
            'the QR code opens it on a phone.',
            style: text.bodyMedium,
          ),
        ),
        if (created?.url != null)
          LinkCard(
            url: created!.url!,
            expiresAt: Dates.tryParse(created.expiresAt),
            group: widget.group.name,
          ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
          child: Align(
            alignment: Alignment.centerLeft,
            child: FilledButton.tonalIcon(
              key: const Key('invite-create'),
              onPressed: _busy || widget.group.archived ? null : _create,
              icon: const Icon(Icons.add_link_rounded),
              label: Text(
                created == null ? 'Create invite link' : 'Create another link',
              ),
            ),
          ),
        ),
        ...switch (invites) {
          AsyncValue(:final value?) => [
            for (final invite in value)
              ListTile(
                key: ValueKey('invite-${invite.id}'),
                leading: const Icon(Icons.link_rounded),
                title: Text(
                  invite.id == created?.id
                      ? 'Link shown above'
                      : 'Link from ${_day(invite.createdAt)}',
                ),
                subtitle: Text('Expires ${_day(invite.expiresAt)}'),
                trailing: IconButton(
                  tooltip: 'Revoke link',
                  icon: const Icon(Icons.link_off_rounded),
                  onPressed: () => _revoke(invite),
                ),
              ),
          ],
          AsyncValue(:final error?) => [
            InlineError(
              error: error,
              onRetry: () => ref.invalidate(groupInvitesProvider(_groupId)),
            ),
          ],
          _ => const [LinearProgressIndicator()],
        },
      ],
    );
  }

  static String _day(String? stamp) {
    final date = Dates.tryParse(stamp);
    return date == null ? '' : Dates.short(date);
  }
}
