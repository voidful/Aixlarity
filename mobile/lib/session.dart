import 'dart:async';
import 'dart:convert';
import 'envelope.dart';
import 'package:flutter/foundation.dart';

import 'billing.dart';
import 'demo.dart';
import 'model.dart';
import 'relay.dart';

class Session extends ChangeNotifier {
  final Relay relay;
  final Vault _vault;
  final Storefront storefront;
  Session(this.relay, this._vault, {Storefront? storefront}) : storefront = storefront ?? Storefront();
  Account? account;
  List<Device> devices = [];
  String? _token;
  bool ready = false, busy = false, syncing = false, connected = false;
  bool _foreground = true, _closed = false;
  bool emailEnabled = false, recoveryEnabled = false, billingEnabled = false;
  String? error;
  int? updated;
  Billing? billing;
  Demo? _demo;
  Timer? _timer;
  Timer? _expiry;
  int? _expires;
  int _generation = 0, _balanceRevision = 0, _configuredAt = 0;

  // Keys survive an app restart in device-only secure storage. A pending
  // pairing gets a short grace period until the next device heartbeat.
  final _projects = <String, ({RequestKey key, int until})>{};
  // The relay allows 12 codes per five-minute window. Keep room for
  // active links while the phone is waiting for recent redemptions.
  static const _projectLimit = 40;
  bool _keysLoaded = false;
  bool get hasProjectKeys => _projects.isNotEmpty;
  bool hasKey(Device device) => device.inbox != null && _projects.containsKey(device.inbox!.tag);

  Future<void> _saveProjects() async {
    if (_vault case ProjectVault store) {
      await store.saveProjects(
        _projects.isEmpty
            ? null
            : jsonEncode({
                'owner': account?.id,
                'projects': [
                  for (final record in _projects.values) {'key': record.key.forVault, 'until': record.until},
                ],
              }),
      );
    }
  }

  Future<void> _restoreProjects(int generation) async {
    // Store builds must not load project keys, even if a relay sends inbox data.
    if (!kDebugMode) return;
    if (_vault case ProjectVault store) {
      if (!_keysLoaded && account?.entitled == true) {
        final saved = await store.readProjects();
        if (_closed || generation != _generation) return;
        if (saved != null) {
          final map = jsonDecode(saved) as Json;
          if (map['owner'] == account?.id) {
            for (final item in (map['projects'] as List).take(_projectLimit)) {
              final key = await RequestKey.restore(item['key'] as String);
              if (_closed || generation != _generation) return;
              _projects[key.tag] = (key: key, until: item['until'] as int);
            }
          }
        }
        _keysLoaded = true;
      }
    }
    // A relay can temporarily omit project inboxes even for paid accounts.
    // A partial snapshot cannot establish that a project was unlinked.
    // Mixed lists can still reclaim unused slots when creating a new code.
    if (account?.entitled != true || !requestsEnabled || devices.any((d) => d.inbox == null)) return;
    await _pruneProjects();
  }

  Future<void> _pruneProjects() async {
    if (!_keysLoaded && _vault is ProjectVault) return;
    final tags = {for (final device in devices) device.inbox?.tag};
    final previous = _projects.length;
    _projects.removeWhere((tag, record) => !tags.contains(tag) && record.until <= now);
    if (previous != _projects.length) await _saveProjects();
  }

  bool requestsEnabled = false;
  bool get demo => _demo != null;
  bool get signedIn => account != null || _token != null;
  bool get fresh => demo || (connected && updated != null && now - updated! < 30);

  void _draw() {
    if (_closed) return;
    // Do not leave details and controls on screen until a successful poll
    // if a subscription ends while the phone has lost connectivity.
    final until = !demo && account?.entitled == true ? account?.expiresAt : null;
    if (until != _expires) {
      _expiry?.cancel();
      _expires = until;
      if (until != null) {
        final wait = until * 1000 - DateTime.now().millisecondsSinceEpoch;
        _expiry = Timer(Duration(milliseconds: wait), () {
          _expires = null;
          _draw();
          unawaited(refresh());
        });
      }
    }
    notifyListeners();
  }

  String get _auth => _token ?? (throw const Failure('unauthorized'));

  Future<void> start() async {
    try {
      _token = await _vault.load();
    } catch (_) {
      error = 'storage';
    }
    ready = true;
    _draw();
    if (_token != null) await _watch();
  }

  Future<void> config() async {
    final flags = await relay.call('GET', 'config', query: {'store': storefront.apple ? 'apple' : 'google'});
    if (_closed) return;
    // A remote flag alone cannot enable the local project preview.
    requestsEnabled = relay.projectPreview && flags['projectRequests'] == true;
    emailEnabled = flags['email'] == true;
    recoveryEnabled = flags['recovery'] == true;
    billingEnabled = flags['billing'] == true;
    _configuredAt = now;
    if (!billingEnabled) {
      billing?.dispose();
      billing = null;
    }
    _draw();
  }

  Future<void> _watch() async {
    _timer?.cancel();
    if (_token == null || !_foreground || _closed) return;
    _timer = Timer.periodic(const Duration(seconds: 10), (_) => refresh());
    await refresh();
  }

  void active(bool foreground) {
    _foreground = foreground;
    _timer?.cancel();
    if (foreground && ready) {
      _watch();
      billing?.reconcile();
    }
  }

  void exercise() {
    if (_token != null || busy) return;
    _demo = Demo();
    account = _demo!.account;
    devices = _demo!.devices;
    error = null;
    updated = now;
    _draw();
  }

  Future<void> sendEmail(String email) async {
    if (!emailEnabled) throw const Failure('unavailable');
    await relay.ok('POST', 'auth/start', body: {'email': email});
  }

  Future<Json> register() async {
    if (!recoveryEnabled) throw const Failure('unavailable');
    final result = await relay.call('POST', 'auth/register', body: {});
    if (result['recovery'] is! String || (result['recovery'] as String).isEmpty) {
      throw const Failure('unavailable');
    }
    return result;
  }

  Future<void> authenticate({String? email, required String code}) async {
    // The registration switch does not invalidate existing recovery codes.
    if (email != null && !emailEnabled) {
      throw const Failure('unavailable');
    }
    final data = email == null
        ? await relay.call('POST', 'auth/recover', body: {'recovery': code})
        : await relay.call('POST', 'auth/verify', body: {'email': email, 'code': code});
    await signIn(data);
  }

  Future<void> signIn(Json data) async {
    final owner = Account.parse(data['account'] as Json);
    final token = data['token'] as String;
    if (token.isEmpty || owner.id.isEmpty || _token != null) throw const Failure('unauthorized');
    try {
      // The recovery secret and email never go to the vault.
      await _vault.save(token);
    } catch (_) {
      throw const Failure('storage');
    }
    _generation++;
    _token = token;
    _demo = null;
    devices = [];
    updated = null;
    account = owner;
    error = null;
    _draw();
    await _watch();
  }

  void _initStore() {
    final id = account?.id;
    if (!billingEnabled || billing != null || id == null || demo || _closed) return;
    final token = _auth;
    bool current() => !_closed && token == _token && id == account?.id && billingEnabled;
    billing = Billing(
      id,
      (proof) async {
        if (!current()) throw const Failure('unauthorized');
        final result = await relay.call('POST', 'billing/verify', token: token, body: proof);
        if (!current()) throw const Failure('unauthorized');
        return Account.parse(result['account'] as Json);
      },
      (verified) {
        if (current()) {
          _balanceRevision++;
          account = verified;
          _draw();
        }
      },
      shop: storefront,
      entitled: () => !current() || account!.entitled,
      beforeBuy: () async {
        // A second phone or the other store may already have activated Pro.
        if (!current()) throw const Failure('unauthorized');
        await config();
        if (!current()) throw const Failure('unavailable');
        final fresh = (await relay.me(token)).account;
        if (!current() || id != fresh.id || busy || !_foreground) throw const Failure('stale');
        if (fresh.pro) {
          // A phone with a fast clock must not pay twice either.
          if (!fresh.entitled) throw const Failure('stale');
          _balanceRevision++;
          account = fresh;
          _draw();
        }
      },
    );
    billing!.reconcile();
  }

  Future<void> refresh() async {
    if (_closed || syncing || busy || !_foreground || _token == null) return;
    syncing = true;
    final generation = _generation, balance = _balanceRevision;
    try {
      final result = await relay.me(_auth);
      if (_closed || _generation != generation) return;
      if (account != null && result.account.id != account!.id) throw const Failure('unauthorized');
      // A poll started before a successful verification can still say Free.
      if (balance == _balanceRevision) account = result.account;
      devices = result.devices;
      updated = now;
      connected = true;
      error = null;
      try {
        await _restoreProjects(generation);
      } catch (_) {
        if (_generation == generation) error = 'storage';
      }
      if (_closed || _generation != generation) return;
      try {
        if (now - _configuredAt >= 300) await config();
        if (!_closed && generation == _generation) _initStore();
      } catch (_) {
        // A store outage must leave the account and desktop controls usable.
        if (billing == null) billingEnabled = false;
      }
    } catch (e) {
      if (_generation != generation || _closed) return;
      connected = false;
      error = e is Failure ? e.code : 'unavailable';
      if (error == 'unauthorized') await _forget();
    } finally {
      if (_generation == generation) syncing = false;
      _draw();
    }
  }

  Future<Pairing?> pair({bool requests = false}) async {
    if (busy) throw const Failure('stale');
    if (requests && (account?.entitled != true || demo)) throw const Failure('pro_required');
    if (requests && (!kDebugMode || !requestsEnabled)) throw const Failure('unavailable');
    // Saving a new pairing replaces the whole key list. Wait until the
    // existing list has been read successfully, including after unlock.
    if (requests && _vault is ProjectVault && !_keysLoaded) throw const Failure('storage');
    if (account == null || devices.length >= account!.limit) throw const Failure('device_limit');
    if (demo) {
      _demo!.add();
      devices = _demo!.devices;
      _draw();
      return null;
    }
    if (!fresh) throw const Failure('offline');
    final owner = account!.id;
    final generation = ++_generation;
    syncing = false;
    busy = true;
    _draw();
    try {
      if (requests) {
        // Creating a new code invalidates unredeemed codes. A previous
        // code may already have been redeemed between two polls.
        await _pruneProjects();
        if (_closed || generation != _generation) throw const Failure('stale');
        if (_projects.length >= _projectLimit) throw const Failure('rate_limited');
      }
      final result = await relay.call('POST', 'pair', token: _auth, body: {});
      final expires = result['expiresAt'] as int;
      final code = result['code'] as String;
      if (!kDebugMode || !requests) return (code: code, expiresAt: expires);
      if (!RegExp(r'^[A-Z2-9]{10}$').hasMatch(code) || expires <= now) throw const Failure('unavailable');
      final key = await RequestKey.generate();
      if (_closed || generation != _generation || account?.id != owner || account?.entitled != true) {
        throw const Failure('stale');
      }
      _projects[key.tag] = (key: key, until: expires + 300);
      try {
        await _saveProjects();
      } catch (_) {
        _projects.remove(key.tag);
        throw const Failure('storage');
      }
      return (code: key.localCode(code), expiresAt: expires);
    } finally {
      busy = false;
      _draw();
    }
  }

  Future<String> sendGoal(
    Device shown,
    String request, {
    bool review = false,
    void Function(String, int)? sending,
  }) async {
    if (demo || account?.entitled != true) throw const Failure('pro_required');
    if (!kDebugMode || !requestsEnabled) throw const Failure('unavailable');
    if (busy || !_foreground || !fresh) throw const Failure('stale');
    final current = devices.where((d) => d.id == shown.id).firstOrNull;
    if (current == null ||
        !shown.available ||
        !current.available ||
        shown.goal?.sequence != current.goal?.sequence ||
        shown.inbox?.tag != current.inbox?.tag ||
        shown.inbox?.nonce != current.inbox?.nonce) {
      throw const Failure('stale');
    }
    final key = _projects[current.inbox!.tag]?.key;
    if (key == null) throw const Failure('project_pair');
    final generation = ++_generation;
    syncing = false;
    busy = true;
    _draw();
    try {
      final route = Relay.deviceRoute(current.id);
      final envelope = await key.seal(current.id, current.goal!.sequence, request, review);
      if (_closed || _generation != generation || !fresh || !_foreground || account?.entitled != true) {
        throw const Failure('stale');
      }
      sending?.call(envelope['nonce'] as String, envelope['expiresAt'] as int);
      await relay.ok('POST', '$route/goals', token: _auth, body: envelope);
      return envelope['nonce'] as String;
    } finally {
      busy = false;
      await refresh();
      _draw();
    }
  }

  // Commands refer to the exact snapshot shown before the confirmation.
  // An older in-flight poll must never overwrite the post-command refresh.
  Future<void> act(Device shown, String action) async {
    if (busy || account == null) throw const Failure('stale');
    final current = devices.where((d) => d.id == shown.id).firstOrNull;
    if (current == null) throw const Failure('stale');
    final unlink = action == 'unlink';
    if (!unlink && !account!.entitled) throw const Failure('pro_required');
    if (!unlink &&
        (!fresh || shown.goal?.sequence != current.goal?.sequence || !current.allows(action, account!))) {
      throw const Failure('stale');
    }
    if (demo) {
      unlink ? _demo!.remove(shown.id) : _demo!.command(shown, action);
      devices = _demo!.devices;
      _draw();
      return;
    }
    _generation++;
    syncing = false;
    busy = true;
    _draw();
    try {
      final path = Relay.deviceRoute(current.id);
      if (unlink) {
        await relay.ok('DELETE', path, token: _auth);
        if (_projects.remove(current.inbox?.tag) != null) {
          try {
            await _saveProjects();
          } catch (_) {
            throw const Failure('storage');
          }
        }
      } else {
        await relay.ok(
          'POST',
          '$path/command',
          token: _auth,
          body: {'sequence': current.goal!.sequence, 'action': action},
        );
      }
    } finally {
      busy = false;
      await refresh();
    }
  }

  Future<void> end({String? confirm}) async {
    if (busy) throw const Failure('stale');
    // A poll can see the revoked token before logout returns. Quiesce it
    // now so a late response cannot sign out the next account.
    _generation++;
    syncing = false;
    busy = true;
    error = null;
    _draw();
    try {
      if (!demo && _token != null) {
        if (confirm != null) {
          await relay.ok(
            'DELETE',
            'account',
            token: _auth,
            body: {account?.email == null ? 'recovery' : 'code': confirm},
          );
        } else {
          try {
            await relay.ok('POST', 'logout', token: _auth, body: {});
          } catch (_) {
            // A lost connection must not lock the user into this phone.
            error = 'local_logout';
          }
        }
      }
      await _forget();
    } finally {
      busy = false;
      _draw();
    }
  }

  Future<void> _forget() async {
    final persisted = _token != null;
    _generation++;
    _timer?.cancel();
    billing?.dispose();
    billing = null;
    _demo = null;
    _token = null;
    _configuredAt = 0;
    _keysLoaded = requestsEnabled = false;
    _projects.clear();
    account = null;
    devices = [];
    syncing = false;
    connected = false;
    updated = null;
    if (persisted) {
      try {
        await _vault.save(null);
        await _saveProjects();
      } catch (_) {
        error = 'storage';
      }
    }
    _draw();
  }

  @override
  void dispose() {
    _closed = true;
    _projects.clear();
    _timer?.cancel();
    _expiry?.cancel();
    billing?.dispose();
    relay.close();
    super.dispose();
  }
}
