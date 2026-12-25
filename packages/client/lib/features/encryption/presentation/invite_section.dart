import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:fairshare/core/ledger.dart';
import 'package:fairshare/core/models/user.dart';
import 'package:fairshare/core/utils/dates.dart';
import 'package:fairshare/core/widgets/avatar.dart';
import 'package:fairshare/core/widgets/states.dart';
import 'package:fairshare/features/encryption/data/providers.dart';
import 'package:fairshare/features/encryption/presentation/compare_dialog.dart';
import 'package:fairshare/features/groups/data/providers.dart';
import 'package:fairshare/features/groups/domain/group.dart';
import 'package:fairshare/features/invites/presentation/link_card.dart';

/// Letting people into an encrypted group: a link, and the people who opened
/// it and wait for a member to compare their code.
class EncryptedInviteSection extends ConsumerStatefulWidget {
  const EncryptedInviteSection({super.key, required this.group});

  final Group group;

  @override
  ConsumerState<EncryptedInviteSection> createState() =>
      _EncryptedInviteSectionState();
}

class _EncryptedInviteSectionState
    extends ConsumerState<EncryptedInviteSection> {
  ({String url, String expiresAt})? _link;
  bool _busy = false;

  Group get _group => widget.group;

  Future<void> _run(
    Future<void> Function(ProviderContainer container) change, {
    String? done,
  }) async {
    setState(() => _busy = true);
    await runChange(context, (container) async {
      await change(container);
      container.invalidate(joinRequestsProvider(_group.id));
    }, done: done);
    if (mounted) setState(() => _busy = false);
  }

  Future<void> _create() => _run((container) async {
    final groups = await container.read(encryptedGroupsProvider.future);
    final link = await groups.invite(_group.id);
    if (mounted) setState(() => _link = link);
  });

  Future<void> _endLinks() async {
    final ok = await confirm(
      context,
      title: 'End all invite links?',
      message:
          'Nobody can ask to join with the links made so far. Members stay '
          'in the group.',
      action: 'End links',
    );
    if (!ok || !mounted) return;
    await _run((container) async {
      final groups = await container.read(encryptedGroupsProvider.future);
      await groups.endLinks(_group.id);
      if (mounted) setState(() => _link = null);
    }, done: 'Links ended');
  }

  Future<void> _review(User person) => _run((container) async {
    final groups = await container.read(encryptedGroupsProvider.future);
    final key = await groups.key(person.id);
    if (!mounted) return;
    final answer = await compareCode(
      context,
      person: person,
      key: key,
      accept: 'Let in',
      refuse: 'Refuse',
      byName: [
        for (final m in _group.members)
          if (m.isPlaceholder) m,
      ],
    );
    if (answer == null) return;
    if (answer.same) {
      await groups.approve(_group.id, person, key, replaces: answer.replaces);
      refreshLedgerIn(container);
    } else {
      await groups.decline(_group.id, person.id);
    }
  });

  Future<void> _remove(User person) => _run((container) async {
    await container
        .read(groupsRepositoryProvider)
        .removeMember(_group.id, person.id);
    refreshLedgerIn(container);
  }, done: '${person.displayName} was removed');

  @override
  Widget build(BuildContext context) {
    final requests = ref.watch(joinRequestsProvider(_group.id));
    final link = _link;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SectionHeader('Invite with a link'),
        const Padding(
          padding: EdgeInsets.fromLTRB(20, 0, 20, 8),
          child: Text(
            'This group is encrypted. People who open the link ask to join, '
            'and a member lets them in after comparing codes. They need '
            'encryption turned on too.',
          ),
        ),
        for (final person in requests.value?.asking ?? const <User>[])
          ListTile(
            key: ValueKey('request-${person.id}'),
            leading: UserAvatar(user: person),
            title: Text(person.displayName),
            subtitle: const Text('Wants to join'),
            trailing: FilledButton.tonal(
              onPressed: _busy ? null : () => _review(person),
              child: const Text('Compare codes'),
            ),
          ),
        for (final person in _group.members)
          if (requests.value?.left.contains(person.id) ?? false)
            ListTile(
              key: ValueKey('left-${person.id}'),
              leading: UserAvatar(user: person),
              title: Text(person.displayName),
              subtitle: const Text('Left the group or refused to join'),
              trailing: TextButton(
                onPressed: _busy ? null : () => _remove(person),
                child: const Text('Remove'),
              ),
            ),
        if (requests.hasError)
          InlineError(
            error: requests.error!,
            onRetry: () => ref.invalidate(joinRequestsProvider(_group.id)),
          ),
        if (link != null)
          LinkCard(
            url: link.url,
            group: _group.name,
            expiresAt: Dates.tryParse(link.expiresAt),
          ),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton.tonalIcon(
                key: const Key('invite-create'),
                onPressed: _busy || _group.archived ? null : _create,
                icon: const Icon(Icons.add_link_rounded),
                label: Text(
                  link == null ? 'Create invite link' : 'Create another link',
                ),
              ),
              TextButton.icon(
                onPressed: _busy ? null : _endLinks,
                icon: const Icon(Icons.link_off_rounded),
                label: const Text('End all links'),
              ),
            ],
          ),
        ),
      ],
    );
  }
}
