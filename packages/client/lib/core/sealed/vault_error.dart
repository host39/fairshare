import 'dart:typed_data';

import 'package:fairshare_vault/vault.dart';

import 'package:fairshare/core/api/api_error.dart';

/// [askVault] with failures as [ApiError]s, whose code is `VAULT_` and the
/// crate's name for the error.
Future<Object?> ask(String name, Object? input) async =>
    (await askFile(name, input)).value;

Future<VaultReply> askFile(
  String name,
  Object? input, {
  Uint8List? data,
}) async {
  try {
    return await askVault(name, input, data: data);
  } on VaultException catch (error) {
    throw vaultError(error);
  }
}

/// The account whose key an error of [Sharing] is about is in `field`.
ApiError vaultError(VaultException error) => ApiError(
  status: 0,
  code: 'VAULT_${error.name}',
  field: error.account,
  message: switch (error.name) {
    'WeakPassphrase' => 'Use at least 12 characters that are hard to guess.',
    'RecoveryTypo' => 'That recovery key has a typing mistake.',
    'WrongSecret' => 'That is not right. Try again.',
    'MissingSlot' => 'This account has no such way to unlock.',
    'Forged' || 'Rollback' || 'Unproven' =>
      'The server sent encryption keys that do not check out. Nothing was '
          'sent. Ask whoever runs the server.',
    'Ended' =>
      'The server says that encryption was turned off. Nothing was sent, and '
          'nothing will be until you say that it was you.',
    'Untrusted' => 'Compare the code of the person who manages this group.',
    'KeyChanged' => 'Someone in this group has a new key. Compare codes again.',
    _ => 'This could not be decrypted.',
  },
);
