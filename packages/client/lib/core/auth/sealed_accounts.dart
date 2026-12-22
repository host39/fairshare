import 'package:splitspends/core/auth/local_store.dart';
import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/core/models/user.dart';

/// The accounts this device knows as encrypted. It remembers them after
/// signing out, so no server can make it take one for a readable account.
class SealedAccounts {
  const SealedAccounts(this._store);

  final LocalStore _store;

  static bool _same(JsonMap known, String server, Me me) =>
      known['account'] == me.accountId ||
      // The server could give an account another id.
      (known['server'] == server &&
          known['email'] != null &&
          known['email'] == me.email?.toLowerCase());

  Future<bool> contains(String server, Me me) async =>
      (await _store.readSealed()).any((known) => _same(known, server, me));

  Future<bool> any(String server) async =>
      (await _store.readSealed()).any((known) => known['server'] == server);

  Future<void> add(String server, Me me) async => _store.writeSealed([
    for (final known in await _store.readSealed())
      if (known['account'] != me.accountId) known,
    {
      'server': server,
      'account': me.accountId,
      'email': me.email?.toLowerCase(),
    },
  ]);

  /// Only for a proof that encryption was turned off, or when the person
  /// says so.
  Future<void> remove(String server, Me me) async => _store.writeSealed([
    for (final known in await _store.readSealed())
      if (!_same(known, server, me)) known,
  ]);
}
