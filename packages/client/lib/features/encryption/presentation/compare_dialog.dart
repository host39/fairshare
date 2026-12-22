import 'package:material_ui/material_ui.dart';

import 'package:splitspends/core/models/user.dart';
import 'package:splitspends/core/sealed/sharing.dart';
import 'package:splitspends/features/encryption/presentation/secret_field.dart';

/// What the person decided: whether the codes match, and whose place the
/// new member takes.
typedef Compared = ({bool same, String? replaces});

/// Shows [person]'s code to compare with what they read out. With
/// [byName], asks whether they are one of those.
Future<Compared?> compareCode(
  BuildContext context, {
  required User person,
  required PersonKey key,
  required String accept,
  required String refuse,
  List<User> byName = const [],
}) => showDialog<Compared>(
  context: context,
  builder: (context) => _CompareDialog(
    person: person,
    personKey: key,
    accept: accept,
    refuse: refuse,
    byName: byName,
  ),
);

class _CompareDialog extends StatefulWidget {
  const _CompareDialog({
    required this.person,
    required this.personKey,
    required this.accept,
    required this.refuse,
    required this.byName,
  });

  final User person;
  final PersonKey personKey;
  final String accept;
  final String refuse;
  final List<User> byName;

  @override
  State<_CompareDialog> createState() => _CompareDialogState();
}

class _CompareDialogState extends State<_CompareDialog> {
  String? _replaces;

  @override
  Widget build(BuildContext context) {
    final name = widget.person.displayName;
    return AlertDialog(
      title: Text(name),
      scrollable: true,
      content: SizedBox(
        width: 380,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text(
              'Ask $name to read out their code, in person or on a call. They '
              'find it in Account, under End-to-end encryption. It has to be '
              'exactly this one:',
            ),
            const SizedBox(height: 12),
            CodeBlock(widget.personKey.code, copied: 'Code copied'),
            if (widget.byName.isNotEmpty) ...[
              const SizedBox(height: 20),
              DropdownButtonFormField<String?>(
                key: const Key('replaces'),
                initialValue: _replaces,
                isExpanded: true,
                decoration: const InputDecoration(
                  labelText: 'In this group they are',
                  helperText: 'Expenses of that name become theirs',
                ),
                items: [
                  const DropdownMenuItem(child: Text('Someone new')),
                  for (final user in widget.byName)
                    DropdownMenuItem(
                      value: user.id,
                      child: Text(user.displayName),
                    ),
                ],
                onChanged: (id) => setState(() => _replaces = id),
              ),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: const Text('Later'),
        ),
        TextButton(
          onPressed: () =>
              Navigator.pop(context, (same: false, replaces: null)),
          child: Text(widget.refuse),
        ),
        FilledButton(
          key: const Key('codes-match'),
          onPressed: () =>
              Navigator.pop(context, (same: true, replaces: _replaces)),
          child: Text(widget.accept),
        ),
      ],
    );
  }
}
