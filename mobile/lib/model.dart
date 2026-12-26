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

class Goal {
  final String state;
  final bool running;
  final int sequence, total, integrated, working, waiting, blocked, needs, workers;
  final double spentUsd;
  final double? budgetUsd;
  final Map<DispatchReason, int> dispatch;

  Goal.parse(Json data)
    : state = data['state'] as String,
      running = data['running'] as bool,
      sequence = data['sequence'] as int,
      total = data['total'] as int,
      integrated = data['integrated'] as int,
      working = data['working'] as int,
      waiting = data['waiting'] as int,
      blocked = data['blocked'] as int,
      needs = data['needs'] as int,
      workers = data['workers'] as int,
      spentUsd = (data['spentUsd'] as num).toDouble(),
      budgetUsd = (data['budgetUsd'] as num?)?.toDouble(),
      dispatch = DispatchReason.parse(data['dispatch'], (data['total'] as int) - (data['integrated'] as int));

  double get fraction => total > 0 ? (integrated / total).clamp(0, 1) : 0;
  bool get atBudget => budgetUsd != null && spentUsd >= budgetUsd!;
}

class Device {
  final String id, label;
  final bool online, allowResume;
  final int? lastSeen;
  final Goal? goal;
  final Receipt? command;

  Device.parse(Json d)
    : id = d['id'] as String,
      label = d['label'] as String,
      online = d['online'] as bool,
      allowResume = d['allowResume'] as bool,
      lastSeen = d['lastSeen'] as int?,
      goal = d['status'] == null ? null : Goal.parse(d['status'] as Json),
      command = d['command'] == null
          ? null
          : (action: d['command']['action'] as String, result: d['command']['result'] as String);

  // These checks are for feedback. Both the relay and the linked desktop
  // must check the current sequence and eligibility again before acting.
  bool allows(String action, Account owner) {
    final g = goal;
    if (!online || g == null || command?.result == 'pending') return false;
    return switch (action) {
      'pause' => g.running && {'running', 'finishing', 'needs_you'}.contains(g.state),
      'drain' => owner.entitled && g.running && g.state == 'running',
      'resume' =>
        owner.entitled && allowResume && !g.running && g.state == 'paused' && !g.atBudget && g.workers > 0,
      _ => false,
    };
  }
}
