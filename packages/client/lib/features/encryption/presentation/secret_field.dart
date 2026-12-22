import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/api/api_error.dart';
import 'package:splitspends/core/widgets/states.dart';

/// A field for a passphrase or a recovery key, hidden until asked.
class SecretField extends StatefulWidget {
  const SecretField({
    super.key,
    required this.controller,
    required this.label,
    this.helper,
    this.error,
    this.onSubmitted,
    this.autofocus = false,
  });

  final TextEditingController controller;
  final String label;
  final String? helper;
  final String? error;
  final VoidCallback? onSubmitted;
  final bool autofocus;

  @override
  State<SecretField> createState() => _SecretFieldState();
}

class _SecretFieldState extends State<SecretField> {
  bool _hidden = true;

  @override
  Widget build(BuildContext context) => TextField(
    controller: widget.controller,
    autofocus: widget.autofocus,
    obscureText: _hidden,
    enableSuggestions: false,
    autocorrect: false,
    onSubmitted: (_) => widget.onSubmitted?.call(),
    decoration: InputDecoration(
      labelText: widget.label,
      helperText: widget.helper,
      helperMaxLines: 3,
      errorText: widget.error,
      errorMaxLines: 3,
      suffixIcon: IconButton(
        tooltip: _hidden ? 'Show' : 'Hide',
        icon: Icon(
          _hidden ? Icons.visibility_outlined : Icons.visibility_off_outlined,
        ),
        onPressed: () => setState(() => _hidden = !_hidden),
      ),
    ),
  );
}

/// Asks for a passphrase and runs [action] with it. The dialog stays open
/// when that fails. True once it succeeded.
Future<bool> askPassphrase(
  BuildContext context, {
  required String title,
  required String message,
  required String action,
  required Future<void> Function(String passphrase) run,
  bool isNew = false,
}) async =>
    await showDialog<bool>(
      context: context,
      barrierDismissible: false,
      builder: (context) => _PassphraseDialog(
        title: title,
        message: message,
        action: action,
        run: run,
        isNew: isNew,
      ),
    ) ??
    false;

class _PassphraseDialog extends StatefulWidget {
  const _PassphraseDialog({
    required this.title,
    required this.message,
    required this.action,
    required this.run,
    required this.isNew,
  });

  final String title;
  final String message;
  final String action;
  final Future<void> Function(String passphrase) run;

  /// Asks twice, because nobody could tell what was mistyped.
  final bool isNew;

  @override
  State<_PassphraseDialog> createState() => _PassphraseDialogState();
}

class _PassphraseDialogState extends State<_PassphraseDialog> {
  final _first = TextEditingController();
  final _second = TextEditingController();
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _first.dispose();
    _second.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    if (_busy) return;
    if (widget.isNew && _first.text != _second.text) {
      setState(() => _error = 'The two passphrases are not the same.');
      return;
    }
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await widget.run(_first.text);
      if (mounted) Navigator.pop(context, true);
    } catch (error) {
      if (mounted) {
        setState(() {
          _busy = false;
          _error = describeError(error);
        });
      }
    }
  }

  @override
  Widget build(BuildContext context) => AlertDialog(
    title: Text(widget.title),
    content: SizedBox(
      width: 380,
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(widget.message),
          const SizedBox(height: 16),
          SecretField(
            key: const Key('passphrase'),
            controller: _first,
            autofocus: true,
            label: widget.isNew ? 'New passphrase' : 'Passphrase',
            error: _error,
            onSubmitted: widget.isNew ? null : _submit,
          ),
          if (widget.isNew) ...[
            const SizedBox(height: 12),
            SecretField(
              key: const Key('passphrase-again'),
              controller: _second,
              label: 'Repeat it',
              onSubmitted: _submit,
            ),
          ],
        ],
      ),
    ),
    actions: [
      TextButton(
        onPressed: _busy ? null : () => Navigator.pop(context, false),
        child: const Text('Cancel'),
      ),
      FilledButton(
        key: const Key('passphrase-submit'),
        onPressed: _busy ? null : _submit,
        child: _busy ? const ButtonSpinner() : Text(widget.action),
      ),
    ],
  );
}

class ButtonSpinner extends StatelessWidget {
  const ButtonSpinner({super.key});

  @override
  Widget build(BuildContext context) => const SizedBox.square(
    dimension: 20,
    child: CircularProgressIndicator(strokeWidth: 2.5),
  );
}

/// A recovery key or the code of a key: large, selectable, with a button
/// that copies it.
class CodeBlock extends StatelessWidget {
  const CodeBlock(this.code, {super.key, required this.copied});

  final String code;

  /// Shown after copying.
  final String copied;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Container(
      padding: const EdgeInsets.fromLTRB(16, 8, 4, 8),
      decoration: BoxDecoration(
        color: scheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(12),
      ),
      child: Row(
        children: [
          Expanded(
            child: SelectableText(
              code,
              style: Theme.of(context).textTheme.titleMedium
                  ?.copyWith(fontFamily: 'monospace'),
            ),
          ),
          IconButton(
            tooltip: 'Copy',
            icon: const Icon(Icons.copy_rounded),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: code));
              if (context.mounted) showMessage(context, copied);
            },
          ),
        ],
      ),
    );
  }
}
