import 'dart:convert';

import 'package:sembast/sembast.dart';
import 'package:splitspends_vault/vault.dart';

import 'package:splitspends/core/storage/local_db.dart';
import 'package:splitspends/core/storage/sealed_factory_io.dart'
    if (dart.library.js_interop) 'package:splitspends/core/storage/sealed_factory_web.dart'
    as impl;

/// The on-device copy of encrypted accounts, one database for each,
/// encrypted with the account's key.
class SealedDatabases {
  const SealedDatabases();

  /// A copy under another key is started over from the server.
  Future<Database> open(String account, String keys) =>
      impl.openSealed(_name(account), codec(account, keys));

  Future<void> delete(String account) => impl.deleteSealed(_name(account));

  static String _name(String account) => 'sealed-$account.db';
}

SembastCodec codec(String account, String keys) => SembastCodec(
  signature: 'fairshare-vault',
  codec: _Sealed(account, {'keys': keys}),
);

class _Sealed extends Codec<Object?, String> {
  _Sealed(this.account, this.holder);

  final String account;
  final Object holder;

  @override
  late final Converter<Object?, String> encoder = _Convert((value) {
    final sealed = askVaultNow('seal', {
      'holder': holder,
      'records': [
        {'id': account, 'value': value},
      ],
    }).value;
    return jsonEncode((sealed! as List).single);
  });

  @override
  late final Converter<String, Object?> decoder = _Convert((line) {
    final opened = askVaultNow('open', {
      'holder': holder,
      'records': [jsonDecode(line)],
    }).value;
    final record = (opened! as List).single as Map<String, Object?>;
    if (record['error'] != null) throw const FormatException('Sealed record');
    return record['value'];
  });
}

class _Convert<S, T> extends Converter<S, T> {
  const _Convert(this._run);

  final T Function(S input) _run;

  @override
  T convert(S input) => _run(input);
}

/// Every store the account's records are in.
final sealedStores = [...Stores.ledger, Stores.comments, Stores.files];
