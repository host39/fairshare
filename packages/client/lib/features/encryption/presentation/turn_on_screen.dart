import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/sealed/vault.dart';
import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/encryption/data/providers.dart';
import 'package:splitspends/features/encryption/presentation/secret_field.dart';
import 'package:splitspends/features/encryption/presentation/sign_in_again.dart';

/// Turning encryption on: a passphrase, then the recovery key, whose last
/// characters the person types back, then the switch itself.
class TurnOnScreen extends ConsumerStatefulWidget {
  const TurnOnScreen({super.key});

  @override
  ConsumerState<TurnOnScreen> createState() => _TurnOnScreenState();
}

class _TurnOnScreenState extends ConsumerState<TurnOnScreen> {
  final _passphrase = TextEditingController();
  final _again = TextEditingController();
  final _ending = TextEditingController();
  NewVault? _vault;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _passphrase.dispose();
    _again.dispose();
    _ending.dispose();
    super.dispose();
  }

  Future<void> _run(Future<void> Function() action) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action();
    } catch (error) {
      if (mounted) setState(() => _error = describeError(error));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _prepare() => _run(() async {
    if (_passphrase.text != _again.text) {
      setState(() => _error = 'The two passphrases are not the same.');
      return;
    }
    final vault = await ref.read(encryptionProvider).prepare(_passphrase.text);
    if (mounted) setState(() => _vault = vault);
  });

  static String _bare(String key) =>
      key.replaceAll(RegExp('[^A-Za-z0-9]'), '').toUpperCase();

  Future<void> _turnOn() => _run(() async {
    final vault = _vault!;
    final key = _bare(vault.recovery);
    if (_bare(_ending.text) != key.substring(key.length - 4)) {
      setState(() => _error = 'Those are not the last 4 characters.');
      return;
    }
    // The dialog and the switch outlive this screen's providers.
    final encryption = ref.read(encryptionProvider);
    final done = await withRecentSignIn(
      context,
      () => encryption.turnOn(vault: vault),
    );
    if (done && mounted) {
      Navigator.pop(context);
      showMessage(context, 'Your account is encrypted');
    }
  });

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final vault = _vault;
    return PopScope(
      canPop: !_busy,
      child: Scaffold(
        appBar: AppBar(title: const Text('Turn on encryption')),
        body: ListView(
          padding: const EdgeInsets.all(20),
          children: [
            MaxWidth(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (vault == null) ...[
                    Text('Choose a passphrase', style: text.titleLarge),
                    const SizedBox(height: 8),
                    const Text(
                      'It opens your expenses on each device. The server never '
                      'sees it, so nobody can reset it for you. A few unrelated '
                      'words work well.',
                    ),
                    const SizedBox(height: 20),
                    SecretField(
                      key: const Key('passphrase'),
                      controller: _passphrase,
                      autofocus: true,
                      label: 'Passphrase',
                      helper: 'At least 12 characters',
                    ),
                    const SizedBox(height: 12),
                    SecretField(
                      key: const Key('passphrase-again'),
                      controller: _again,
                      label: 'Repeat it',
                      onSubmitted: _prepare,
                    ),
                  ] else ...[
                    Text('Keep your recovery key', style: text.titleLarge),
                    const SizedBox(height: 8),
                    const Text(
                      'It opens your account when you forget the passphrase. '
                      'Without both, your expenses are lost for good. Write it '
                      'down or save it in a password manager. It is shown only '
                      'now.',
                    ),
                    const SizedBox(height: 20),
                    CodeBlock(
                      key: const Key('recovery-key'),
                      vault.recovery,
                      copied: 'Recovery key copied',
                    ),
                    const SizedBox(height: 20),
                    TextField(
                      key: const Key('recovery-ending'),
                      controller: _ending,
                      autocorrect: false,
                      enableSuggestions: false,
                      textCapitalization: TextCapitalization.characters,
                      onSubmitted: (_) => _turnOn(),
                      decoration: const InputDecoration(
                        labelText: 'Its last 4 characters',
                        helperText: 'To check that you kept it',
                      ),
                    ),
                  ],
                  if (_error != null) ...[
                    const SizedBox(height: 16),
                    Text(
                      _error!,
                      key: const Key('turn-on-error'),
                      style: TextStyle(
                        color: Theme.of(context).colorScheme.error,
                      ),
                    ),
                  ],
                  const SizedBox(height: 24),
                  FilledButton(
                    key: const Key('turn-on-next'),
                    onPressed: _busy
                        ? null
                        : (vault == null ? _prepare : _turnOn),
                    child: _busy
                        ? const ButtonSpinner()
                        : Text(vault == null ? 'Continue' : 'Encrypt'),
                  ),
                  if (_busy && vault != null) ...[
                    const SizedBox(height: 12),
                    Text(
                      'Encrypting everything. Keep the app open.',
                      textAlign: TextAlign.center,
                      style: text.bodySmall,
                    ),
                  ],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
