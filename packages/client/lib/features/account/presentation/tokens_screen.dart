import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/utils/dates.dart';
import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/account/data/providers.dart';
import 'package:splitspends/features/account/domain/api_token.dart';
import 'package:splitspends/features/account/presentation/providers.dart';

/// Personal API tokens for the MCP server and other clients.
class TokensScreen extends ConsumerWidget {
  const TokensScreen({super.key});

  Future<void> _create(BuildContext context) async {
    final input = await showDialog<TokenInput>(
      context: context,
      builder: (context) => const _NewDialog(),
    );
    if (input == null || !context.mounted) return;
    final container = ProviderScope.containerOf(context, listen: false);
    try {
      final created = await container
          .read(tokensRepositoryProvider)
          .create(input);
      container.invalidate(tokensProvider);
      if (!context.mounted) return;
      // The secret is shown only once, so only Done closes the dialog.
      await showDialog<void>(
        context: context,
        barrierDismissible: false,
        builder: (context) => _TokenCreatedDialog(token: created.secret),
      );
    } catch (error) {
      if (!context.mounted) return;
      showError(
        context,
        error is ApiError && error.needsRecentSignIn
            ? const ApiError.conflict(
                'Creating a token needs a recent sign-in. Sign out, sign in '
                'again, then create it.',
              )
            : error,
      );
    }
  }

  Future<void> _revoke(BuildContext context, ApiToken token) async {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('Revoke "${token.name}"?'),
        content: const Text(
          'Clients using this token stop working until you give them a '
          'new one.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.pop(context, false),
            child: const Text('Keep'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context, true),
            child: const Text('Revoke'),
          ),
        ],
      ),
    );
    if (ok != true || !context.mounted) return;
    final container = ProviderScope.containerOf(context, listen: false);
    try {
      await container.read(tokensRepositoryProvider).revoke(token.id);
      container.invalidate(tokensProvider);
    } catch (error) {
      if (context.mounted) showError(context, error);
    }
  }

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final tokens = ref.watch(tokensProvider);
    final server = ref.watch(sessionProvider).value?.serverUrl ?? '';
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    return Scaffold(
      appBar: AppBar(title: const Text('API tokens')),
      floatingActionButton: FloatingActionButton.extended(
        onPressed: () => _create(context),
        icon: const Icon(Icons.add_rounded),
        label: const Text('New token'),
      ),
      body: ListView(
        padding: const EdgeInsets.only(bottom: 96),
        children: [
          MaxWidth(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                Card(
                  margin: const EdgeInsets.all(16),
                  color: scheme.secondaryContainer,
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          'Use Split Spends from AI assistants',
                          style: text.titleMedium,
                        ),
                        const SizedBox(height: 6),
                        Text(
                          'Tokens let MCP clients (like Claude) read balances and add '
                          'expenses on your behalf. Point your client at '
                          '$server/mcp and send the token as a Bearer header. '
                          'Treat tokens like passwords; revoke any you no longer use.',
                          style: text.bodyMedium,
                        ),
                      ],
                    ),
                  ),
                ),
                AsyncView(
                  value: tokens,
                  onRetry: () => ref.invalidate(tokensProvider),
                  data: (items) => items.isEmpty
                      ? const EmptyState(
                          icon: Icons.key_off_rounded,
                          title: 'No tokens yet',
                        )
                      : Column(
                          children: [
                            for (final t in items)
                              ListTile(
                                leading: const Icon(Icons.key_rounded),
                                title: Text(t.name),
                                subtitle: Text(
                                  '${t.canWrite ? 'Reads and changes' : 'Reads only'}'
                                  ' · created ${Dates.relative(Dates.tryParse(t.createdAt) ?? DateTime.now())}'
                                  '${t.lastUsedAt == null ? ' · never used' : ' · used ${Dates.relative(Dates.tryParse(t.lastUsedAt) ?? DateTime.now())}'}',
                                ),
                                trailing: TextButton(
                                  onPressed: () => _revoke(context, t),
                                  child: const Text('Revoke'),
                                ),
                              ),
                          ],
                        ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// Asks for the new token's name. It owns its controller, so the field
/// outlives the dialog's closing animation.
class _NewDialog extends StatefulWidget {
  const _NewDialog();

  @override
  State<_NewDialog> createState() => _NewDialogState();
}

class _NewDialogState extends State<_NewDialog> {
  final _name = TextEditingController(text: 'MCP');
  var _canWrite = true;
  var _days = 90;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _create() {
    final name = _name.text.trim();
    if (name.isEmpty) return;
    Navigator.pop(
      context,
      TokenInput(name: name, canWrite: _canWrite, days: _days),
    );
  }

  @override
  Widget build(BuildContext context) {
    return AlertDialog(
      title: const Text('New API token'),
      scrollable: true,
      content: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          TextField(
            controller: _name,
            autofocus: true,
            maxLength: 64,
            decoration: const InputDecoration(
              labelText: 'Name',
              hintText: 'Claude Desktop, laptop…',
            ),
            onSubmitted: (_) => _create(),
          ),
          DropdownButtonFormField<int>(
            key: const Key('token-days'),
            initialValue: _days,
            decoration: const InputDecoration(labelText: 'Expires after'),
            items: const [
              DropdownMenuItem(value: 30, child: Text('30 days')),
              DropdownMenuItem(value: 90, child: Text('90 days')),
              DropdownMenuItem(value: 365, child: Text('A year')),
            ],
            onChanged: (days) => setState(() => _days = days ?? _days),
          ),
          SwitchListTile(
            key: const Key('token-write'),
            contentPadding: EdgeInsets.zero,
            title: const Text('May add and change'),
            subtitle: const Text('Off: it only reads.'),
            value: _canWrite,
            onChanged: (value) => setState(() => _canWrite = value),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Cancel'),
        ),
        FilledButton(onPressed: _create, child: const Text('Create')),
      ],
    );
  }
}

class _TokenCreatedDialog extends StatelessWidget {
  const _TokenCreatedDialog({required this.token});

  final String token;

  @override
  Widget build(BuildContext context) {
    return PopScope(
      canPop: false,
      child: AlertDialog(
        title: const Text('Copy your token'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            const Text('You will not see it again.'),
            const SizedBox(height: 12),
            Container(
              padding: const EdgeInsets.all(12),
              decoration: BoxDecoration(
                color: Theme.of(context).colorScheme.surfaceContainerHighest,
                borderRadius: BorderRadius.circular(12),
              ),
              child: SelectableText(
                token,
                style: const TextStyle(fontFamily: 'monospace'),
              ),
            ),
          ],
        ),
        actions: [
          TextButton.icon(
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: token));
              if (context.mounted) showMessage(context, 'Token copied');
            },
            icon: const Icon(Icons.copy_rounded),
            label: const Text('Copy'),
          ),
          FilledButton(
            onPressed: () => Navigator.pop(context),
            child: const Text('Done'),
          ),
        ],
      ),
    );
  }
}
