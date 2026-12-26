import 'model.dart';

/// The exercise has no Relay, billing channel or vault. A tap advances the
/// example locally, so it remains repeatable in airplane mode.
class Demo {
  int serial = 0;
  final List<Json> _rows = [];
  final account = Account('practice', null, true, now + 86400);

  Demo() {
    add('Studio Mac', 'running', 8, 3, 2, 0);
    add('Build • Linux', 'paused', 4, 0, 0, 0);
    add('Design • PC', 'needs_you', 6, 1, 0, 1);
  }

  void add([
    String? label,
    String state = 'running',
    int done = 1,
    int working = 2,
    int blocked = 0,
    int needs = 0,
  ]) {
    serial++;
    _rows.add({
      'id': 'demo$serial',
      'label': label ?? 'Laptop $serial',
      'allowResume': true,
      'online': true,
      'lastSeen': now,
      'status': <String, dynamic>{
        'sequence': 4,
        'state': state,
        'running': state != 'paused',
        'total': 16,
        'integrated': done,
        'working': working,
        'waiting': 16 - done - working - blocked,
        'blocked': blocked,
        'needs': needs,
        'workers': 4,
        'spentUsd': done * .12,
        'budgetUsd': 5.0,
      },
    });
    _preview(_rows.last['status'] as Json);
  }

  // Only the offline demo invents a queue. Recompute after every action so
  // the preview never assigns more tickets than the four demo slots allow.
  static void _preview(Json status) {
    final waiting = status['waiting'] as int;
    final free = (status['workers'] as int) - (status['working'] as int);
    final ready = status['state'] == 'needs_you' ? 0 : waiting.clamp(0, free);
    final rest = waiting - ready;
    final overlap = rest > 1 ? 1 : 0;
    status['dispatch'] = <String, int>{
      'ready': ready,
      'prerequisite': rest ~/ 2,
      'overlap': overlap,
      if (status['state'] == 'needs_you')
        'quota': rest - rest ~/ 2 - overlap
      else
        'workers': rest - rest ~/ 2 - overlap,
    };
  }

  List<Device> get devices => _rows.map(Device.parse).toList();
  void remove(String id) => _rows.removeWhere((row) => row['id'] == id);

  void command(Device device, String action) {
    final row = _rows.singleWhere((row) => row['id'] == device.id);
    final data = row['status'] as Json;
    final g = device.goal!;
    final resume = action == 'resume';
    final done = g.integrated + (action == 'drain' ? g.working : 0);
    final working = resume ? (g.total - done - g.blocked).clamp(0, g.workers) : 0;
    data.addAll({
      'sequence': g.sequence + 1,
      'state': resume ? 'running' : 'paused',
      'running': resume,
      'working': working,
      'integrated': done,
      'waiting': g.total - done - working - g.blocked,
      'spentUsd': done * .12,
    });
    _preview(data);
    row['lastSeen'] = now;
    row['command'] = {'action': action, 'result': 'applied'};
  }
}
