import 'package:fairshare/core/api/api_client.dart';
import 'package:fairshare/core/api/api_error.dart';
import 'package:fairshare/core/sealed/keyring.dart';
import 'package:fairshare/core/sealed/vault_error.dart';

/// A vault made on this device that the server does not know yet.
typedef NewVault = ({Object? body, String keys, int epoch, String recovery});

enum Standing { locked, unlocked }

/// The account's key vault at `/api/auth/vault`.
class Vault {
  Vault(this._api, this._ring, this.account);

  static const _path = '/api/auth/vault';

  /// Without a response cache: an old answer looks like a rollback.
  final ApiClient _api;
  final KeyRing _ring;
  final String account;

  Future<JsonMap?> _header() async {
    try {
      return await _api.getData(_path, (d) => d as JsonMap);
    } on ApiError catch (error) {
      if (error.code == 'VAULT_MISSING') return null;
      rethrow;
    }
  }

  Future<JsonMap> _present() async =>
      await _header() ?? (throw ApiError.notFound('Encryption key'));

  Future<Kept> _kept() async => await _ring.read(account) ?? const Kept();

  Future<bool> get exists async => await _header() != null;

  /// Makes the keys. [create] sends them once the person kept `recovery`.
  Future<NewVault> prepare(String passphrase) async {
    final next = await _api.getData(
      '$_path/next',
      (d) => (d as JsonMap)['epoch'] as int,
    );
    final seen = (await _kept()).epoch + 1;
    final epoch = next > seen ? next : seen;
    final made = await ask('createVault', {
      'passphrase': passphrase,
      'start': epoch,
    }) as JsonMap;
    return (
      body: made['vault'],
      keys: made['keys'] as String,
      epoch: epoch,
      recovery: made['recovery'] as String,
    );
  }

  Future<void> create(NewVault vault) async {
    await _api.post(_path, vault.body);
    await _ring.write(account, Kept(keys: vault.keys, epoch: vault.epoch));
  }

  Future<void> unlock({String? passphrase, String? recovery}) async {
    final header = await _present();
    final kept = await _kept();
    final opened = await ask('unlock', {
      'header': header,
      'passphrase': ?passphrase,
      'recovery': ?recovery,
      if (kept.epoch > 0) 'seen': kept.epoch,
    }) as JsonMap;
    await _ring.write(
      account,
      Kept(
        keys: opened['keys'] as String,
        epoch: header['epoch'] as int,
        revision: kept.revision,
      ),
    );
  }

  /// What the server's vault means for this device. An error means that
  /// nothing may be sent, also `VAULT_Ended`: the key signed the end of
  /// encryption, and only the person knows whether they meant it.
  Future<Standing> standing() async {
    final header = await _header();
    final kept = await _kept();
    final retired = (await _api.getList(
      '$_path/retired',
      (item) => item,
    )).items;
    final answer = await ask('standing', {
      'keys': kept.keys,
      'seen': kept.epoch,
      'header': header,
      'retired': retired,
    });
    final standing = Standing.values.byName(answer as String);
    if (standing == Standing.unlocked) {
      await _ring.write(account, kept.copyWith(epoch: header!['epoch'] as int));
    }
    return standing;
  }

  /// Sets a new passphrase, or makes a new recovery key and returns it.
  Future<String?> change({
    String? passphrase,
    bool renewRecovery = false,
  }) async {
    final kept = await _kept();
    final edited = await ask('changeVault', {
      'header': await _present(),
      'keys': kept.keys,
      'seen': kept.epoch,
      'passphrase': ?passphrase,
      'renewRecovery': renewRecovery,
    }) as JsonMap;
    await _api.patchData(_path, edited['change'], (_) {});
    await _ring.write(account, kept.copyWith(epoch: edited['epoch'] as int));
    return edited['recovery'] as String?;
  }

  /// Deletes the vault, once every record is readable without it.
  Future<void> disable() async {
    // The signed end cannot be taken back, so a server that refuses it does
    // not get it.
    await _api.send('GET', '$_path/disable');
    final kept = await _kept();
    final body = await ask('disableVault', {
      'header': await _present(),
      'keys': kept.keys,
      'seen': kept.epoch,
    });
    await _api.post('$_path/disable', body);
    await _ring.write(account, kept.ended);
  }
}
