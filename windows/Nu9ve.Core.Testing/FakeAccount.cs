using System.Text.Json.Nodes;
using Nu9ve.Account;
using Nu9ve.Agent;
using Nu9ve.Engine;

namespace Nu9ve.Testing;

/// <summary>
/// A fake of the suite account (nu9ve-agent-v1 §5.2 to §5.4) for the tests of an app's «Cuenta» page, the pair of Swift's
/// <c>FakeAccount</c>: an agent that announces <c>cloud_v1</c> and keeps an account in memory, so the page can go through
/// logging in, the devices, the space's key and what the machine publishes without a browser, a module or the network.
///
/// <c>cloud_login</c> answers a waiting login at once; the test then calls <see cref="FinishLogin"/> (the person came
/// back) or <see cref="FailLogin"/>. <see cref="SetLicense"/> gives the account a license, and <see cref="SetClaim"/> says
/// what the cloud signs for <c>cloud_license_claim</c>.
/// <see cref="Fail"/> makes the next calls of one method fail.
/// <code>var client = new AccountClient(new FakeAccount(loggedIn: true));</code>
/// </summary>
public sealed class FakeAccount : IAgentLink
{
    public const string ThisMachine = "esta-maquina-de-prueba-00000000000000000000";
    public const string OtherMachine = "otra-maquina-de-prueba-00000000000000000000";
    public const string Phone = "telefono-de-prueba-000000000000000000000000";
    public const string PhoneDevice = "8a1f2b3c-4d5e-4f60-8a71-b2c3d4e5f607";
    public const string Principal = "00000000-0000-4000-8000-000000000001";

    /// <summary>The six words of the waiting phone.</summary>
    public static readonly IReadOnlyList<string> PhoneWords = ["ficción", "diana", "noche", "aduana", "sangre", "atento"];

    /// <summary>The 24 words <c>cloud_space_create</c> gives, and <c>cloud_space_recover</c> takes. A test value: no key has them.</summary>
    public static readonly IReadOnlyList<string> RecoveryWords =
    [
        "semana", "obra", "demora", "pomelo", "arduo", "erizo", "grieta", "funda", "ceniza", "peine", "famoso", "uña",
        "vivo", "niebla", "red", "gaita", "maleta", "agotar", "trozo", "laico", "ámbito", "líder", "órbita", "máscara",
    ];

    readonly Lock gate = new();
    readonly List<(string Method, JsonObject Params)> received = [];
    readonly Dictionary<string, (string Code, string Message)> failures = [];
    readonly List<JsonObject> devices = [];
    readonly List<JsonObject> pending = [];
    readonly List<JsonObject> holders = [];
    readonly List<JsonObject> feeds = [];
    readonly List<JsonObject> licenses = [];
    readonly SortedDictionary<string, string> apps = new(StringComparer.Ordinal);
    readonly SortedSet<string> off = new(StringComparer.Ordinal);
    readonly SortedDictionary<string, List<string>> docs = new(StringComparer.Ordinal);
    readonly Dictionary<string, List<JsonObject>> foreign = [];
    IReadOnlyList<string> capabilities;
    JsonObject? login;
    JsonObject? claim;
    bool loggedIn, revoked, syncEnabled = true, creating, holdTurns, claimScope, loginClaims;
    string here = "ready";
    int syncCalls;

    /// <param name="loggedIn">Starts with a session, two machines and a phone waiting for the key.</param>
    /// <param name="capabilities">What the agent announces; empty: there is no agent.</param>
    public FakeAccount(bool loggedIn = false, IReadOnlyList<string>? capabilities = null)
    {
        this.loggedIn = loggedIn;
        this.capabilities = capabilities ?? ["devices_v1", AccountClient.Capability];
        if (!loggedIn) return;
        devices.Add(Device("PC de prueba", ThisMachine, "windows"));
        devices.Add(Device("Mac del estudio", OtherMachine, "macos"));
        AddPending("iPhone", "ios", Phone, PhoneWords);
        holders.Add(new() { ["key_thumbprint"] = ThisMachine, ["name"] = "PC de prueba", ["platform"] = "windows" });
    }

    static JsonObject Device(string name, string thumbprint, string platform) => new()
    {
        ["name"] = name, ["platform"] = platform, ["key_thumbprint"] = thumbprint,
        ["created_at"] = "2026-12-14T11:58:29Z", ["last_seen_at"] = "2026-12-14T12:18:17Z",
    };

    // What the test does

    /// <summary>Every request it got, oldest first.</summary>
    public IReadOnlyList<(string Method, JsonObject Params)> Received { get { lock (gate) return [.. received]; } }

    /// <summary>The parameters of each call of <paramref name="method"/>.</summary>
    public IReadOnlyList<JsonObject> ParamsOf(string method) => [.. Received.Where(r => r.Method == method).Select(r => r.Params)];

    /// <summary>The agent stops, starts or changes: empty for no agent.</summary>
    public void Announce(params string[] now) { lock (gate) capabilities = now; }

    /// <summary>The person came back from the browser: logged in, and this machine registered.</summary>
    public void FinishLogin()
    {
        lock (gate)
        {
            login = null;
            loggedIn = true;
            revoked = false;
            claimScope = loginClaims;
            if (devices.All(d => Text(d, "key_thumbprint") != ThisMachine)) devices.Insert(0, Device("PC de prueba", ThisMachine, "windows"));
        }
    }

    public void FailLogin(string code = "auth_error", string message = "El usuario no dio su consentimiento.")
    {
        lock (gate) login = new() { ["state"] = "failed", ["code"] = code, ["message"] = message };
    }

    /// <summary>The account revoked this machine from elsewhere.</summary>
    public void RevokeThisMachineElsewhere()
    {
        lock (gate)
        {
            loggedIn = false;
            revoked = true;
            devices.RemoveAll(d => Text(d, "key_thumbprint") == ThisMachine);
        }
    }

    /// <summary>Every next call of <paramref name="method"/> fails with this error, until <paramref name="code"/> is null.</summary>
    public void Fail(string method, string? code, string message = "")
    {
        lock (gate)
        {
            if (code is null) failures.Remove(method);
            else failures[method] = (code, message);
        }
    }

    /// <summary>The account has this license; one with the same id is replaced (revoked meanwhile, for example).</summary>
    public void SetLicense(string id, string product, string updatesUntil, string? file, bool revoked = false)
    {
        lock (gate)
        {
            licenses.RemoveAll(l => Text(l, "id") == id);
            licenses.Add(License(id, product, updatesUntil, file, "purchase", revoked));
        }
    }

    /// <summary>The account no longer has any license.</summary>
    public void RemoveLicenses() { lock (gate) licenses.Clear(); }

    static JsonObject License(string id, string product, string updatesUntil, string? file, string source, bool revoked = false) => new()
    {
        ["id"] = id, ["product"] = product, ["edition"] = "full", ["kind"] = source == "claim" ? "gift" : "purchase", ["licensee"] = "Eva",
        ["issued_at"] = "2026-12-14T18:30:00Z", ["updates_until"] = updatesUntil, ["state"] = revoked ? "revoked" : "active",
        ["revoked_at"] = revoked ? "2026-12-20T10:00:00Z" : null, ["source"] = source, ["order"] = null, ["file"] = file,
    };

    /// <summary>
    /// What the cloud answers to the next claims: that license, with <paramref name="file"/> as it signs it for the account.
    /// Without it a claim is <c>bad_license</c>. The session needs a login with <c>claim</c>; else it is <c>missing_scope</c>.
    /// </summary>
    public void SetClaim(string id, string product, string updatesUntil, string file)
    {
        lock (gate) claim = License(id, product, updatesUntil, file, "claim");
    }

    /// <summary><c>no_space</c>, <c>needs_approval</c> or <c>ready</c>.</summary>
    public void SetSpace(string here) { lock (gate) this.here = here; }

    public void AddPending(string name, string platform, string thumbprint, IReadOnlyList<string> words)
    {
        lock (gate)
            pending.Add(new()
            {
                ["key_thumbprint"] = thumbprint, ["name"] = name, ["platform"] = platform, ["created_at"] = "2026-12-16T18:02:00Z",
                ["words"] = Array(words.Select(w => (JsonNode?)w)),
            });
    }

    /// <summary>A source of another device, as <c>cloud_sync_state</c> shows it.</summary>
    public void AddFeed(string app, string deviceId = PhoneDevice, string name = "iPhone", string state = "ok", int items = 1,
        bool active = true, string? message = null)
    {
        lock (gate)
        {
            var feed = new JsonObject
            {
                ["device"] = new JsonObject { ["device_id"] = deviceId, ["name"] = name, ["platform"] = "ios", ["key_thumbprint"] = Phone, ["active"] = active },
                ["app"] = app, ["state"] = state, ["seq_applied"] = items, ["items"] = items, ["last_change_at"] = "2026-12-16T18:02:12Z", ["conflicts"] = 0,
            };
            if (message is not null) feed["message"] = message;
            feeds.Add(feed);
        }
    }

    /// <summary>Another device published <paramref name="document"/> as its <paramref name="doc"/>.</summary>
    public void AddForeignDoc(string doc, JsonObject document, string deviceId = PhoneDevice)
    {
        lock (gate)
        {
            if (!foreign.TryGetValue(doc, out var list)) foreign[doc] = list = [];
            list.Add(new()
            {
                ["device_id"] = deviceId, ["writer"] = Phone, ["version"] = list.Count + 1, ["written_at"] = "2026-12-18T10:00:00Z",
                ["document_untrusted"] = document.DeepClone(),
            });
        }
    }

    /// <summary>While on, a document given to <c>cloud_doc_publish</c> waits for its turn instead of going out.</summary>
    public void HoldDocTurns(bool on) { lock (gate) holdTurns = on; }

    /// <summary>The apps whose folder this machine publishes, with their history (<c>none</c> or <c>all</c>).</summary>
    public IReadOnlyDictionary<string, string> Publishing { get { lock (gate) return new Dictionary<string, string>(apps); } }

    /// <summary>How many passes apps asked for.</summary>
    public int SyncNowCalls { get { lock (gate) return syncCalls; } }

    // The agent's side

    public bool Serves(string capability) { lock (gate) return capabilities.Contains(capability); }

    public async Task<JsonNode?> CallAsync(string method, JsonObject parameters, string capability, TimeSpan timeout, CancellationToken cancel = default)
    {
        cancel.ThrowIfCancellationRequested();
        await Task.Yield();
        lock (gate)
        {
            if (capabilities.Count == 0) throw EngineException.FromClient(EngineErrorCodes.EngineUnavailable, "El agente no está corriendo.");
            if (!capabilities.Contains(capability)) throw EngineException.FromClient(AgentErrorCodes.NotSupported, $"Este agente no sirve {capability}.");
            received.Add((method, parameters.DeepClone().AsObject()));
            if (failures.TryGetValue(method, out var failure)) throw Error(failure.Code, failure.Message);
            // A copy: the caller never holds what the fake keeps.
            return Answer(method, parameters).DeepClone();
        }
    }

    static EngineException Error(string code, string message) =>
        EngineException.FromEngineError(new JsonObject { ["code"] = code, ["message"] = message });

    static string? Text(JsonObject o, string key) => o[key] is JsonValue v && v.TryGetValue(out string? s) ? s : null;
    static bool Flag(JsonObject o, string key) => o[key] is JsonValue v && v.TryGetValue(out bool b) && b;
    static JsonArray Array(IEnumerable<JsonNode?> items) => new([.. items.Select(i => i?.DeepClone())]);

    JsonObject Current(JsonObject device)
    {
        var copy = device.DeepClone().AsObject();
        copy["current"] = Text(device, "key_thumbprint") == ThisMachine;
        return copy;
    }

    void NeedLogin()
    {
        if (!loggedIn)
            throw revoked ? Error("device_revoked", "La cuenta revocó esta máquina.") : Error("not_logged_in", "No hay sesión en esta máquina.");
    }

    JsonObject Find(List<JsonObject> among, JsonObject p, string code, string message) =>
        among.Find(d => Text(d, "key_thumbprint") == Text(p, "key_thumbprint")) ?? throw Error(code, message);

    JsonObject Answer(string method, JsonObject p)
    {
        switch (method)
        {
            case "cloud_state":
                var state = new JsonObject { ["logged_in"] = loggedIn, ["login"] = login?.DeepClone() };
                if (loggedIn)
                {
                    state["principal"] = Principal;
                    state["scopes"] = new JsonArray("devices:manage");
                    state["device"] = devices.Find(d => Text(d, "key_thumbprint") == ThisMachine) is { } me ? Current(me) : null;
                }
                else if (revoked) state["revoked"] = true;
                return state;
            case "cloud_login":
                if (login is null || Text(login, "state") != "waiting" || Flag(p, "restart"))
                {
                    loginClaims = Flag(p, "claim");
                    login = new() { ["state"] = "waiting", ["url"] = "http://localhost:8790/auth?client_id=nu9ve-agent", ["since"] = "2026-12-14T12:00:00Z" };
                }
                return login;
            case "cloud_login_cancel":
                var was = login is not null && Text(login, "state") == "waiting";
                if (was) login = null;
                return new() { ["cancelled"] = was };
            case "cloud_logout":
                loggedIn = false;
                return new() { ["logged_in"] = false };
            case "cloud_devices":
                NeedLogin();
                return new() { ["devices"] = Array(devices.Select(Current)) };
            case "cloud_licenses":
                NeedLogin();
                return new() { ["licenses"] = Array(licenses.Where(l => Text(p, "product") is not { } product || Text(l, "product") == product)) };
            case "cloud_license_claim":
                NeedLogin();
                if (string.IsNullOrEmpty(Text(p, "file"))) throw Error("invalid_params", "file.");
                if (!claimScope) throw Error("missing_scope", "Vuelve a entrar para dar ese permiso.");
                if (claim is null) throw Error("bad_license", "Esa licencia no sirve.");
                licenses.RemoveAll(l => Text(l, "id") == Text(claim, "id"));
                licenses.Add(claim.DeepClone().AsObject());
                return new() { ["license"] = claim.DeepClone() };
            case "cloud_device_rename":
                NeedLogin();
                var renamed = Find(devices, p.ContainsKey("key_thumbprint") ? p : new() { ["key_thumbprint"] = ThisMachine }, "cloud_error", "No existe ese dispositivo.");
                renamed["name"] = Text(p, "name");
                return Current(renamed);
            case "cloud_device_revoke":
                NeedLogin();
                devices.Remove(Find(devices, p, "cloud_error", "No existe ese dispositivo."));
                if (Text(p, "key_thumbprint") == ThisMachine) loggedIn = false;
                return new() { ["key_thumbprint"] = Text(p, "key_thumbprint"), ["revoked_at"] = "2026-12-14T12:30:00Z" };
            case "cloud_space_state":
                NeedLogin();
                return new()
                {
                    ["space_id"] = "k7q2m9x4b8c1d5f6g0h3j7n2p4", ["here"] = here, ["epoch"] = here == "no_space" ? null : 1, ["rotate"] = false,
                    ["pending"] = Array(pending), ["holders"] = Array(holders), ["recovery"] = here != "no_space",
                };
            case "cloud_space_create":
                NeedLogin();
                creating = true;
                return new() { ["words"] = Array(RecoveryWords.Select(w => (JsonNode?)w)), ["token"] = "crear-0001" };
            case "cloud_space_create_confirm":
                if (!creating || Text(p, "token") != "crear-0001") throw Error("invalid_params", "Ese token no es de una llave por confirmar.");
                creating = false;
                here = "ready";
                return new() { ["epoch"] = 1 };
            case "cloud_space_recover":
                if (Text(p, "words")?.Split(' ').Length != 24) throw Error("invalid_params", "wrong_count");
                here = "ready";
                return new() { ["epoch"] = 1 };
            case "cloud_device_approve" or "cloud_device_reject":
                NeedLogin();
                if (here != "ready") throw Error("space_locked", "Esta máquina no tiene la llave.");
                var device = Find(pending, p, "not_pending", "Ese dispositivo no espera aprobación.");
                if (method == "cloud_device_approve" && !JsonNode.DeepEquals(p["words"], device["words"]))
                    throw Error("words_mismatch", "Las palabras no son las de esa llave.");
                pending.Remove(device);
                if (method == "cloud_device_reject") return new() { ["key_thumbprint"] = Text(device, "key_thumbprint"), ["state"] = "rejected" };
                holders.Add(new() { ["key_thumbprint"] = Text(device, "key_thumbprint"), ["name"] = Text(device, "name"), ["platform"] = Text(device, "platform") });
                return new() { ["epoch"] = 1 };
            case "cloud_sync_state":
                return new()
                {
                    ["enabled"] = syncEnabled, ["feeds"] = Array(feeds), ["publish_error"] = null,
                    ["published"] = syncCalls == 0 ? new JsonArray() : Array(apps.Keys.Select(a => new JsonObject { ["app"] = a, ["published"] = true, ["seq"] = 1, ["compacted"] = false })),
                    ["last_poll_at"] = syncCalls > 0 ? "2026-12-16T18:03:00Z" : null, ["next_poll_at"] = syncCalls > 0 ? "2026-12-16T18:18:00Z" : null,
                };
            case "cloud_sync_set":
                syncEnabled = Flag(p, "enabled");
                return new() { ["enabled"] = syncEnabled };
            case "cloud_sync_now":
                syncCalls++;
                return new() { ["started"] = true };
            case "cloud_sync_forget":
                return new()
                {
                    ["removed"] = feeds.RemoveAll(f => Text(f["device"]!.AsObject(), "device_id") == Text(p, "device_id") && Text(f, "app") == Text(p, "app")) > 0,
                };
            case "cloud_publish_state":
                return new()
                {
                    ["apps"] = Array(apps.Select(a => new JsonObject { ["app"] = a.Key, ["history"] = a.Value, ["seq"] = 0, ["state"] = "waiting", ["published_at"] = null })),
                    ["docs"] = Array(docs.Select(d => new JsonObject
                    {
                        ["doc"] = d.Key, ["version"] = d.Value.Count, ["published_at"] = d.Value.Count == 0 ? null : "2026-12-18T10:00:00Z", ["waiting"] = false, ["due_at"] = null,
                    })),
                    ["off"] = Array(off.Select(a => (JsonNode?)a)),
                };
            case "cloud_publish_set":
                NeedLogin();
                var app = Text(p, "app") ?? throw Error("invalid_params", "app y enabled.");
                if (Flag(p, "enabled"))
                {
                    apps[app] = Flag(p, "history") ? "all" : "none";
                    off.Remove(app);
                }
                else
                {
                    apps.Remove(app);
                    off.Add(app);
                }
                return new() { ["app"] = app, ["enabled"] = Flag(p, "enabled") };
            case "cloud_doc_set":
                NeedLogin();
                if (Flag(p, "enabled")) docs.TryAdd(Text(p, "doc")!, []);
                else docs.Remove(Text(p, "doc")!);
                return new() { ["doc"] = Text(p, "doc"), ["enabled"] = Flag(p, "enabled") };
            case "cloud_doc_publish":
                NeedLogin();
                var name = Text(p, "doc")!;
                if (!docs.TryGetValue(name, out var sent)) throw Error("not_enabled", "Esta máquina no publica ese documento.");
                if (holdTurns) return new() { ["doc"] = name, ["published"] = false, ["version"] = sent.Count, ["waiting"] = true, ["due_at"] = "2026-12-18T10:01:00Z" };
                var json = p["document"]!.ToJsonString();
                var fresh = sent.LastOrDefault() != json;
                if (fresh) sent.Add(json);
                return new() { ["doc"] = name, ["published"] = fresh, ["version"] = sent.Count, ["waiting"] = false };
            case "cloud_doc_read":
                NeedLogin();
                return new() { ["doc"] = Text(p, "doc"), ["docs"] = Array(foreign.GetValueOrDefault(Text(p, "doc") ?? "") ?? []), ["refused"] = 0 };
            default:
                throw Error(EngineErrorCodes.UnknownMethod, method);
        }
    }
}
