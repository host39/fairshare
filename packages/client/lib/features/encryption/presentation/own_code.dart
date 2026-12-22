import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/widgets/states.dart';
import 'package:splitspends/features/encryption/data/providers.dart';
import 'package:splitspends/features/encryption/presentation/secret_field.dart';

/// The person's own code under [text], which says what it is for.
class OwnCode extends ConsumerWidget {
  const OwnCode(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context, WidgetRef ref) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Text(text),
      const SizedBox(height: 12),
      switch (ref.watch(ownCodeProvider)) {
        AsyncValue(:final value?) => CodeBlock(
          key: const Key('own-code'),
          value,
          copied: 'Code copied',
        ),
        AsyncValue(:final error?) => InlineError(
          error: error,
          onRetry: () => ref.invalidate(ownCodeProvider),
        ),
        _ => const LinearProgressIndicator(),
      },
    ],
  );
}
