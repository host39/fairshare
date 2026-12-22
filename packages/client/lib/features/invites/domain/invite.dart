import 'package:splitspends/core/api/address.dart';
import 'package:splitspends/core/models/json.dart';
import 'package:splitspends/features/groups/domain/group.dart';

/// A group invite link. [token] and [url] are only known right after the
/// link is created; the server keeps just a hash.
class Invite {
  const Invite({
    required this.id,
    this.token,
    this.url,
    this.createdBy,
    this.expiresAt,
    this.createdAt,
  });

  factory Invite.fromJson(JsonMap json) => Invite(
    id: json['id'] as String,
    token: json['token'] as String?,
    url: json['url'] as String?,
    createdBy: json['createdBy'] as String?,
    expiresAt: json['expiresAt'] as String?,
    createdAt: json['createdAt'] as String?,
  );

  final String id;
  final String? token;
  final String? url;
  final String? createdBy;
  final String? expiresAt;
  final String? createdAt;
}

/// What anyone holding a link sees before joining.
class InvitePreview {
  const InvitePreview({
    required this.groupName,
    this.emoji = '',
    this.color,
    this.memberCount = 0,
    this.invitedBy = '',
  });

  factory InvitePreview.fromJson(JsonMap json) => InvitePreview(
    groupName: (json['groupName'] as String?) ?? '',
    emoji: (json['emoji'] as String?) ?? '',
    color: json['color'] as String?,
    memberCount: (json['memberCount'] as num?)?.toInt() ?? 0,
    invitedBy: (json['invitedBy'] as String?) ?? '',
  );

  final String groupName;
  final String emoji;
  final String? color;
  final int memberCount;
  final String invitedBy;
}

/// An invite link split into the server it belongs to and its token.
class JoinLink {
  const JoinLink({required this.token, this.server, this.manager, this.code});

  /// Accepts a full link (`https://split.example.com/join/<token>`) or a bare
  /// token. Returns null for anything else, including plain `http://` links
  /// outside the local network (see [origin]).
  static JoinLink? parse(String input) {
    final text = input.trim();
    if (text.isEmpty) return null;
    if (_token.hasMatch(text)) return JoinLink(token: text);
    final uri = Uri.tryParse(text.contains('://') ? text : 'https://$text');
    if (uri == null) return null;
    final segments = uri.pathSegments.where((s) => s.isNotEmpty).toList();
    final at = segments.lastIndexOf('join');
    if (at < 0 || at != segments.length - 2) return null;
    final token = segments.last;
    if (!_token.hasMatch(token)) return null;
    final server = _server(uri, segments.sublist(0, at));
    if (server == null) return null;
    final (:manager, :code) = encrypted(uri.fragment);
    return JoinLink(token: token, server: server, manager: manager, code: code);
  }

  /// What the link to an encrypted group says after its `#`, which browsers
  /// never send to the server: whose link it is and the code of their key.
  static ({String? manager, String? code}) encrypted(String fragment) {
    final values = Uri.splitQueryString(fragment);
    final manager = values['from'], code = values['code'];
    return manager == null || code == null
        ? (manager: null, code: null)
        : (manager: manager, code: code);
  }

  /// The server address a link names (such as its `?server=`), or null when
  /// the app must not talk to it: anything but http and https, and plain
  /// `http://` outside the local network, which would carry the sign-in
  /// code and session unencrypted.
  static String? origin(String address) {
    final uri = Uri.tryParse(address.trim());
    if (uri == null) return null;
    return _server(uri, uri.pathSegments.where((s) => s.isNotEmpty).toList());
  }

  static String? _server(Uri uri, List<String> path) {
    // Only http and https have an origin; other schemes are not links to a
    // server at all.
    if (!(uri.isScheme('http') || uri.isScheme('https')) || uri.host.isEmpty) {
      return null;
    }
    final server = uri.origin + (path.isEmpty ? '' : '/${path.join('/')}');
    return publicPlainServer(server) ? null : server;
  }

  static final _token = RegExp(r'^[A-Za-z0-9_-]{20,128}$');

  final String token;

  /// The server's address, null when only a token was given.
  final String? server;

  /// Set for encrypted groups, see [encrypted].
  final String? manager;
  final String? code;
}

/// Invite links need a server.
abstract interface class InvitesRepository {
  Future<Invite> create(String groupId);

  /// Active links, without tokens.
  Future<List<Invite>> list(String groupId);

  Future<void> revoke(String groupId, String inviteId);

  /// Joins the group behind [token] (nothing changes if already a member).
  Future<Group> accept(String token);
}

/// The public preview, read before signing in, so it takes the server
/// explicitly like login does.
abstract interface class InvitePreviews {
  Future<InvitePreview> preview(String serverUrl, String token);
}
