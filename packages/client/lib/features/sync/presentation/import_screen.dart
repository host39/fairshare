import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/features/sync/data/providers.dart';
import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/auth/session.dart';
import 'package:splitspends/core/utils/dates.dart';
import 'package:splitspends/features/auth/domain/auth_repository.dart';
import 'package:splitspends/features/auth/presentation/auth_layout.dart';
import 'package:splitspends/features/sync/domain/import_payload.dart';

final _summaryProvider = FutureProvider.autoDispose<ImportSummary>(
  (ref) => ref.watch(importServiceProvider).summary(),
);

/// After signing in from on-device mode: upload local data, or start fresh.
/// Either way the local copy stays on this device.
class ImportScreen extends ConsumerStatefulWidget {
  const ImportScreen({super.key, required this.login});

  final LoginResult login;

  @override
  ConsumerState<ImportScreen> createState() => _ImportScreenState();
}

class _ImportScreenState extends ConsumerState<ImportScreen> {
  bool _busy = false;
  String? _error;

  Future<void> _finish() => ref
      .read(sessionProvider.notifier)
      .signIn(token: widget.login.token, me: widget.login.me);

  Future<void> _upload() => _run(() async {
    final server = ref.read(sessionProvider).value?.serverUrl ?? '';
    await ref
        .read(importServiceProvider)
        .upload(serverUrl: server, token: widget.login.token);
    await _finish();
  });

  /// Runs [action] with the buttons disabled and shows what went wrong.
  Future<void> _run(Future<void> Function() action) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } catch (error) {
      if (!mounted) return;
      setState(
        () => _error = error is ApiError && error.field != null
            ? '${describeError(error)} (${error.field})'
            : describeError(error),
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final skip = _busy ? null : () => _run(_finish);
    const skipLabel = Text('Start fresh (keep local copy)');
    if (widget.login.me.encrypted) {
      return AuthLayout(
        title: 'Your account is encrypted',
        subtitle:
            'On-device data cannot be uploaded into an encrypted account. It '
            'stays on this device until you remove it in Account.',
        children: [
          FilledButton(
            key: const Key('import-skip'),
            onPressed: skip,
            child: const Text('Continue'),
          ),
        ],
      );
    }
    final summary = ref.watch(_summaryProvider).value;
    final server = ref.watch(sessionProvider).value?.serverUrl ?? '';
    final uploaded = summary?.uploaded;
    final sameServer =
        uploaded != null &&
        normalizeServerUrl(uploaded.server) == normalizeServerUrl(server);
    final otherAccount =
        uploaded?.user != null && uploaded?.user != widget.login.me.id;
    // Uploading to the same account again is safe but rarely wanted. The
    // server keeps the ids of what another account received, so uploading
    // them to this one is refused.
    final again = sameServer && !otherAccount;
    final scheme = Theme.of(context).colorScheme;
    String count(int n, String one, String many) => '$n ${n == 1 ? one : many}';
    final what = summary == null
        ? 'your on-device data'
        : '${count(summary.groups, 'group', 'groups')}, '
              '${count(summary.expenses, 'expense', 'expenses')} and '
              '${count(summary.people, 'person', 'people')}';
    final uploadIcon = _busy
        ? const SizedBox.square(
            dimension: 18,
            child: CircularProgressIndicator(strokeWidth: 2),
          )
        : const Icon(Icons.cloud_upload_rounded);
    return AuthLayout(
      title: 'Bring your data along?',
      subtitle:
          'Upload $what from this device to your account? People you added '
          'with an email are matched to their accounts; the rest are added '
          'by name. Nothing is emailed during the upload.',
      children: [
        if (uploaded != null) ...[
          Text(
            again
                ? 'You already uploaded this data to this server on '
                      '${Dates.short(uploaded.at.toLocal())}.'
                : sameServer
                ? 'You uploaded this data to another account on this server '
                      'on ${Dates.short(uploaded.at.toLocal())}. Its groups '
                      'and expenses are already there, in that account.'
                : 'You uploaded this data to '
                      '${Uri.tryParse(uploaded.server)?.host ?? uploaded.server}'
                      ' on ${Dates.short(uploaded.at.toLocal())}.',
            style: Theme.of(context).textTheme.bodyMedium,
          ),
          const SizedBox(height: 16),
        ],
        if (_error != null) ...[
          Text(_error!, style: TextStyle(color: scheme.error)),
          const SizedBox(height: 16),
        ],
        if (sameServer) ...[
          FilledButton(
            key: const Key('import-skip'),
            onPressed: skip,
            child: skipLabel,
          ),
          const SizedBox(height: 12),
          OutlinedButton.icon(
            key: const Key('import-upload'),
            onPressed: _busy ? null : _upload,
            icon: uploadIcon,
            label: Text(again ? 'Upload again' : 'Upload'),
          ),
        ] else ...[
          FilledButton.icon(
            key: const Key('import-upload'),
            onPressed: _busy ? null : _upload,
            icon: uploadIcon,
            label: const Text('Upload'),
          ),
          const SizedBox(height: 12),
          OutlinedButton(
            key: const Key('import-skip'),
            onPressed: skip,
            child: skipLabel,
          ),
        ],
        const SizedBox(height: 16),
        Text(
          'Either way, the on-device copy stays here until you remove it '
          'in Account.',
          style: Theme.of(context).textTheme.bodySmall,
        ),
      ],
    );
  }
}
