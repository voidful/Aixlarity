typedef Json = Map<String, dynamic>;
typedef Pairing = ({String code, int expiresAt});
typedef Snapshot = ({Account account, List<Device> devices});
typedef Receipt = ({String action, String result});
int get now => DateTime.now().millisecondsSinceEpoch ~/ 1000;

class Failure implements Exception {
  final String code;
  const Failure(this.code);
}

class Account {
  final String id;
  final String? email;
  final bool pro;
  final int? expiresAt;

  const Account(this.id, this.email, this.pro, this.expiresAt);
  Account.parse(Json data)
    : this(data['id'] as String, data['email'] as String?, data['pro'] as bool, data['expiresAt'] as int?);

  bool get entitled => pro && expiresAt != null && expiresAt! > now;
  int get limit => entitled ? 5 : 1;
}

/// The relay provides counts, never ticket text, names or provider details.
/// Keep the display order fixed so a refresh doesn't move rows under a finger.
enum DispatchReason {
  ready('ready'),
  prerequisite('prerequisite'),
  checkDependency('check_dependency'),
  overlap('overlap'),
  workers('workers'),
  providerCapacity('provider_capacity'),
  cooldown('cooldown'),
  quota('quota'),
  budget('budget'),
  held('held'),
  planning('planning'),
  draining('draining');

  const DispatchReason(this.key);
  final String key;

  // Older desktops omit the preview. If a preview is malformed, leave the
  // rest of the goal and its existing control checks intact.
  static Map<DispatchReason, int> parse(Object? raw, int unfinished) {
    if (raw is! Map || raw.isEmpty || raw.length > values.length) return const {};
    final counts = <DispatchReason, int>{};
    var known = 0;
    for (final reason in values) {
      if (!raw.containsKey(reason.key)) continue;
      final count = raw[reason.key];
      if (count is! int || count < 0 || count > unfinished) return const {};
      unfinished -= count;
      known++;
      if (count > 0) counts[reason] = count;
    }
    return known == raw.length ? Map.unmodifiable(counts) : const {};
  }
}

/// The only work information a free connection receives. A progress update
/// has no command sequence and cannot be used to construct a remote action.
class Progress {
  final int total, integrated;
  Progress.parse(Json data) : total = data['total'] as int, integrated = data['integrated'] as int;

  double get fraction => total > 0 ? (integrated / total).clamp(0, 1) : 0;
}

class Goal extends Progress {
  final String state;
  final bool running;
  final int sequence, working, waiting, blocked, needs, workers;
  final double spentUsd;
  final double? budgetUsd;
  final Map<DispatchReason, int> dispatch;

  Goal.parse(super.data)
    : state = data['state'] as String,
      running = data['running'] as bool,
      sequence = data['sequence'] as int,
      working = data['working'] as int,
      waiting = data['waiting'] as int,
      blocked = data['blocked'] as int,
      needs = data['needs'] as int,
      workers = data['workers'] as int,
      spentUsd = (data['spentUsd'] as num).toDouble(),
      budgetUsd = (data['budgetUsd'] as num?)?.toDouble(),
      dispatch = DispatchReason.parse(data['dispatch'], (data['total'] as int) - (data['integrated'] as int)),
      super.parse();

  bool get atBudget => budgetUsd != null && spentUsd >= budgetUsd!;
}

class GoalInbox {
  final String tag;
  final bool ready;
  final String? nonce, result;
  const GoalInbox._(this.tag, this.ready, this.nonce, this.result);

  static GoalInbox? parse(Object? raw) {
    if (raw is! Json ||
        raw['tag'] is! String ||
        raw['ready'] is! bool ||
        !RegExp(r'^[A-Za-z0-9_-]{22}$').hasMatch(raw['tag'])) {
      return null;
    }
    final nonce = raw['nonce'], result = raw['result'];
    if ((nonce == null) != (result == null)) return null;
    if (nonce != null &&
        (nonce is! String ||
            !RegExp(r'^[A-Za-z0-9_-]{16}$').hasMatch(nonce) ||
            !{'pending', 'expired', 'applied', 'denied', 'stale', 'failed'}.contains(result))) {
      return null;
    }
    return GoalInbox._(raw['tag'], raw['ready'], nonce, result);
  }
}

class Device {
  final String id, label;
  final bool online, allowResume, included;
  final int? lastSeen;
  final Progress? progress;
  final Goal? goal;
  final Receipt? command;
  final GoalInbox? inbox;

  // A desktop can authorize several projects under the same alias. Show
  // a short public link reference without sharing the project path.
  String get reference => id.length >= 6 ? id.substring(0, 6).toUpperCase() : id;
  String get linkName => inbox == null ? label : '$reference · $label';

  // A completed plan is a decision on the desktop, even when the
  // scheduler has no individual permission requests. Keep the original
  // counters and all remote command checks unchanged.
  bool get awaitingPlanReview {
    final g = goal;
    return inbox != null && g != null && g.state == 'draft' && g.total > 0 && !g.running && g.needs == 0;
  }

  int get decisions => awaitingPlanReview ? 1 : goal?.needs ?? 0;

  bool get available {
    final g = goal;
    return included &&
        online &&
        g != null &&
        !g.running &&
        inbox?.ready == true &&
        inbox?.result != 'pending' &&
        command?.result != 'pending' &&
        ({'finished', 'accepted', 'stopped'}.contains(g.state) ||
            (g.state == 'draft' && g.total == 0 && g.workers == 0));
  }

  factory Device.parse(Json d, {bool details = true, bool visible = true}) {
    final included = visible && d['included'] != false;
    return Device._(d, included, included && details);
  }

  Device._(Json d, this.included, bool details)
    : id = d['id'] as String,
      label = d['label'] as String,
      online = included && d['online'] == true,
      allowResume = details && d['allowResume'] == true,
      lastSeen = included ? d['lastSeen'] as int? : null,
      progress = included && (d['progress'] ?? d['status']) != null
          ? Progress.parse((d['progress'] ?? d['status']) as Json)
          : null,
      goal = !details || d['status'] == null ? null : Goal.parse(d['status'] as Json),
      inbox = details ? GoalInbox.parse(d['inbox']) : null,
      command = !details || d['command'] == null
          ? null
          : (action: d['command']['action'] as String, result: d['command']['result'] as String);

  // These checks are for feedback. Both the relay and the linked desktop
  // must check the current sequence and eligibility again before acting.
  bool allows(String action, Account owner) {
    final g = goal;
    if (!owner.entitled ||
        !online ||
        g == null ||
        command?.result == 'pending' ||
        inbox?.result == 'pending') {
      return false;
    }
    return switch (action) {
      'pause' => g.running && {'running', 'finishing', 'needs_you'}.contains(g.state),
      'drain' => g.running && g.state == 'running',
      'resume' => allowResume && !g.running && g.state == 'paused' && !g.atBudget && g.workers > 0,
      _ => false,
    };
  }
}
