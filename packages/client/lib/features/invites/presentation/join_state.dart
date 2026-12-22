import 'package:splitspends/core/api/api_client.dart';
import 'package:splitspends/core/auth/session.dart';

/// What the person can do with a link, given their session.
enum JoinState { join, otherServer, onDevice, signIn }

/// Decides [JoinState] for a link to [server].
JoinState joinState(Session session, String server) {
  if (session.isConnected) {
    return normalizeServerUrl(session.serverUrl) == normalizeServerUrl(server)
        ? JoinState.join
        : JoinState.otherServer;
  }
  return session.isLocal ? JoinState.onDevice : JoinState.signIn;
}
