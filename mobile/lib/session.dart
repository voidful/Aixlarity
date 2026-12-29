import 'dart:async';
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

  Future<Pairing?> pair() async {
    if (account == null || devices.length >= account!.limit) throw const Failure('device_limit');
    if (demo) {
      _demo!.add();
      devices = _demo!.devices;
      _draw();
      return null;
    }
    if (!fresh) throw const Failure('offline');
    final result = await relay.call('POST', 'pair', token: _auth, body: {});
    return (code: result['code'] as String, expiresAt: result['expiresAt'] as int);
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
    error = null;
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
  }

  Future<void> _forget() async {
    final persisted = _token != null;
    _generation++;
    _timer?.cancel();
    billing?.dispose();
    billing = null;
    _demo = null;
    _token = null;
    account = null;
    devices = [];
    syncing = false;
    connected = false;
    updated = null;
    if (persisted) {
      try {
        await _vault.save(null);
      } catch (_) {
        error = 'storage';
      }
    }
    _draw();
  }

  @override
  void dispose() {
    _closed = true;
    _timer?.cancel();
    _expiry?.cancel();
    billing?.dispose();
    relay.close();
    super.dispose();
  }
}
