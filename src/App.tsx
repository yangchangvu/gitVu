import { useState, useEffect, useCallback } from "react";
import { invoke } from "@tauri-apps/api/core";

interface Account {
  id: string;
  label: string;
  name: string;
  email: string;
  provider: string;
  ssh_key_path: string | null;
  https_token_label: string | null;
  https_username: string | null;
  use_ssh: boolean;
}

interface AccountInput {
  label: string;
  name: string;
  email: string;
  provider: string;
  ssh_key_path: string | null;
  https_token: string | null;
  https_username: string | null;
  use_ssh: boolean;
}

interface CurrentIdentity {
  name: string;
  email: string;
  provider: string;
  ssh_identity: string | null;
  matched_account_id: string | null;
}

const DEFAULT_INPUT: AccountInput = {
  label: "",
  name: "",
  email: "",
  provider: "github",
  ssh_key_path: "~/.ssh/id_ed25519",
  https_token: null,
  https_username: null,
  use_ssh: true,
};

const inputCls = "w-full px-2.5 py-1.5 bg-zinc-700 rounded border border-zinc-600 text-sm";
const btnCls = "px-2.5 py-1.5 rounded text-xs font-medium transition disabled:opacity-50";
const btnSm = "px-2 py-1 rounded text-xs transition disabled:opacity-50";

export default function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [activeId, setActiveId] = useState<string | null>(null);
  const [showForm, setShowForm] = useState(false);
  const [editId, setEditId] = useState<string | null>(null);
  const [form, setForm] = useState<AccountInput>(DEFAULT_INPUT);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [generatedKey, setGeneratedKey] = useState<string | null>(null);
  const [showGenDialog, setShowGenDialog] = useState(false);
  const [currentIdentity, setCurrentIdentity] = useState<CurrentIdentity | null>(null);

  const showToast = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast(null), 3000);
  };

  const load = useCallback(async () => {
    try {
      const list = await invoke<Account[]>("list_accounts");
      const active = await invoke<Account | null>("get_active_account");
      const identity = await invoke<CurrentIdentity>("detect_current_git_identity");
      setAccounts(list);
      setActiveId(active?.id ?? null);
      setCurrentIdentity(identity);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  useEffect(() => {
    load();
  }, [load]);

  const handleSwitch = async (id: string) => {
    setLoading(true);
    setError(null);
    try {
      await invoke("switch_account", { id });
      setActiveId(id);
      const identity = await invoke<CurrentIdentity>("detect_current_git_identity");
      setCurrentIdentity(identity);
      showToast("Account switched");
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const openAdd = () => {
    setForm(DEFAULT_INPUT);
    setEditId(null);
    setShowForm(true);
    setError(null);
  };

  const openEdit = (acc: Account) => {
    setForm({
      label: acc.label,
      name: acc.name,
      email: acc.email,
      provider: acc.provider,
      ssh_key_path: acc.ssh_key_path,
      https_token: null,
      https_username: acc.https_username,
      use_ssh: acc.use_ssh,
    });
    setEditId(acc.id);
    setShowForm(true);
    setError(null);
  };

  const handleSave = async () => {
    setLoading(true);
    setError(null);
    try {
      if (editId) {
        await invoke("update_account", { id: editId, input: form });
      } else {
        await invoke("add_account", { input: form });
      }
      setShowForm(false);
      await load();
      showToast(editId ? "Account updated" : "Account added");
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleDelete = async (id: string) => {
    if (!confirm("Delete this account?")) return;
    setLoading(true);
    try {
      await invoke("delete_account", { id });
      await load();
      showToast("Account deleted");
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleGenerateKey = async () => {
    if (!form.label.trim() || !form.email.trim()) {
      setError("Fill in Label and Email first to generate SSH key");
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const result = await invoke<{
        private_key_path: string;
        public_key_path: string;
        public_key_content: string;
      }>("generate_ssh_key", {
        label: form.label,
        email: form.email,
      });
      setForm({ ...form, ssh_key_path: result.private_key_path });
      setGeneratedKey(result.public_key_content);
      setShowGenDialog(true);
      showToast("SSH key generated");
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const copyToClipboard = (text: string) => {
    navigator.clipboard.writeText(text);
    showToast("Copied to clipboard");
  };

  const handleTestSsh = async (account: Account) => {
    setLoading(true);
    setError(null);
    try {
      const host = account.provider === "gitlab" ? "gitlab.com" : account.provider === "bitbucket" ? "bitbucket.org" : "github.com";
      const result = await invoke<string>("test_ssh_connection", { host });
      showToast(result);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleCopyPublicKey = async (account: Account) => {
    if (!account.ssh_key_path) return;
    setLoading(true);
    setError(null);
    try {
      const pubKey = await invoke<string>("read_account_public_key", {
        sshKeyPath: account.ssh_key_path,
      });
      copyToClipboard(pubKey.trim());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="h-screen bg-zinc-900 text-zinc-100 p-3 font-sans overflow-hidden flex flex-col">
      <div className="max-w-3xl mx-auto w-full flex-1 flex flex-col min-h-0">
        <header className="flex items-center justify-between mb-2 shrink-0">
          <div className="flex items-center gap-3">
            <h1 className="text-xl font-bold text-red-400">gitVu</h1>
            {currentIdentity && (
              <span className="text-xs text-zinc-500">
                {currentIdentity.name} &lt;{currentIdentity.email}&gt;
                {currentIdentity.ssh_identity && ` · ${currentIdentity.ssh_identity.split('/').pop()}`}
              </span>
            )}
          </div>
          <button
            onClick={openAdd}
            disabled={loading}
            className={`${btnCls} bg-red-600 hover:bg-red-700`}
          >
            + Add
          </button>
        </header>

        {error && (
          <div className="mb-2 p-2 bg-red-900/50 border border-red-700 rounded text-xs text-red-200 shrink-0">
            {error}
          </div>
        )}

        {showForm && (
          <div className="mb-2 p-3 bg-zinc-800 rounded-lg border border-zinc-700 grid grid-cols-2 gap-2 shrink-0">
            <input
              className={inputCls}
              placeholder="Label (Work, Personal)"
              value={form.label}
              onChange={(e) => setForm({ ...form, label: e.target.value })}
            />
            <select
              className={inputCls}
              value={form.provider}
              onChange={(e) => setForm({ ...form, provider: e.target.value })}
            >
              <option value="github">GitHub</option>
              <option value="gitlab">GitLab</option>
              <option value="bitbucket">Bitbucket</option>
            </select>
            <input
              className={inputCls}
              placeholder="Git user.name"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
            />
            <input
              className={inputCls}
              placeholder="Git user.email"
              value={form.email}
              onChange={(e) => setForm({ ...form, email: e.target.value })}
            />
            <label className="flex items-center gap-2 text-xs col-span-2">
              <input
                type="checkbox"
                checked={form.use_ssh}
                onChange={(e) => setForm({ ...form, use_ssh: e.target.checked })}
              />
              Use SSH (uncheck for HTTPS)
            </label>
            {form.use_ssh ? (
              <div className="flex gap-2 col-span-2">
                <input
                  className={`${inputCls} flex-1`}
                  placeholder="SSH key path"
                  value={form.ssh_key_path ?? ""}
                  onChange={(e) => setForm({ ...form, ssh_key_path: e.target.value || null })}
                />
                <button
                  onClick={handleGenerateKey}
                  disabled={loading || !form.label || !form.email}
                  className={`${btnCls} bg-emerald-700 hover:bg-emerald-600 whitespace-nowrap`}
                  title="Generate SSH key"
                >
                  Generate
                </button>
              </div>
            ) : (
              <>
                <input
                  className={inputCls}
                  placeholder="HTTPS username"
                  value={form.https_username ?? ""}
                  onChange={(e) => setForm({ ...form, https_username: e.target.value || null })}
                />
                <input
                  className={inputCls}
                  placeholder="HTTPS token"
                  type="password"
                  value={form.https_token ?? ""}
                  onChange={(e) => setForm({ ...form, https_token: e.target.value || null })}
                />
              </>
            )}
            <div className="flex gap-2 col-span-2">
              <button
                onClick={handleSave}
                disabled={loading}
                className={`${btnCls} bg-red-600 hover:bg-red-700`}
              >
                {editId ? "Update" : "Add"}
              </button>
              <button
                onClick={() => setShowForm(false)}
                className={`${btnCls} bg-zinc-700 hover:bg-zinc-600`}
              >
                Cancel
              </button>
            </div>
          </div>
        )}

        <div className="flex-1 overflow-y-auto min-h-0">
          {accounts.length === 0 && !showForm ? (
            <div className="text-center py-12 text-zinc-500">
              <p className="text-sm">No accounts yet. Click "+ Add" to start.</p>
            </div>
          ) : (
            <div className="space-y-1.5">
              {accounts.map((acc) => (
                <div
                  key={acc.id}
                  className={`p-2.5 rounded-lg border transition flex items-center justify-between ${
                    acc.id === activeId
                      ? "bg-red-950/40 border-red-700"
                      : "bg-zinc-800 border-zinc-700 hover:border-zinc-600"
                  }`}
                >
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-sm">{acc.label}</span>
                      {acc.id === activeId && (
                        <span className="px-1.5 py-0.5 bg-red-600 text-[10px] rounded">active</span>
                      )}
                      <span className="text-[10px] text-zinc-500 uppercase">{acc.provider}</span>
                      <span className="text-[10px] text-zinc-500">{acc.use_ssh ? "SSH" : "HTTPS"}</span>
                    </div>
                    <div className="text-xs text-zinc-400 truncate">
                      {acc.name} &lt;{acc.email}&gt;
                    </div>
                  </div>
                  <div className="flex gap-1 ml-2 shrink-0">
                    {acc.id !== activeId && (
                      <button
                        onClick={() => handleSwitch(acc.id)}
                        disabled={loading}
                        className={`${btnSm} bg-red-600 hover:bg-red-700`}
                      >
                        Switch
                      </button>
                    )}
                    {acc.use_ssh && acc.ssh_key_path && (
                      <>
                        <button
                          onClick={() => handleCopyPublicKey(acc)}
                          disabled={loading}
                          className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                          title="Copy public key"
                        >
                          Key
                        </button>
                        <button
                          onClick={() => handleTestSsh(acc)}
                          disabled={loading}
                          className={`${btnSm} bg-zinc-700 hover:bg-emerald-700`}
                          title="Test SSH"
                        >
                          Test
                        </button>
                      </>
                    )}
                    <button
                      onClick={() => openEdit(acc)}
                      className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                    >
                      Edit
                    </button>
                    <button
                      onClick={() => handleDelete(acc.id)}
                      className={`${btnSm} bg-zinc-700 hover:bg-red-800`}
                    >
                      Del
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {toast && (
        <div className="fixed bottom-4 right-4 px-3 py-1.5 bg-zinc-800 border border-zinc-700 rounded text-xs shadow-lg">
          {toast}
        </div>
      )}

      {showGenDialog && generatedKey && (
        <div className="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4">
          <div className="bg-zinc-800 rounded-lg border border-zinc-600 p-4 max-w-xl w-full">
            <h3 className="text-base font-semibold mb-1 text-emerald-400">
              SSH Key Generated
            </h3>
            <p className="text-xs text-zinc-400 mb-2">
              Copy to GitHub → Settings → SSH and GPG keys → New SSH key
            </p>
            <div className="relative">
              <textarea
                readOnly
                className="w-full h-24 p-2 bg-zinc-900 rounded border border-zinc-700 text-[10px] font-mono resize-none"
                value={generatedKey}
              />
              <button
                onClick={() => copyToClipboard(generatedKey)}
                className="absolute top-1.5 right-1.5 px-2 py-1 bg-emerald-700 hover:bg-emerald-600 rounded text-[10px] transition"
              >
                Copy
              </button>
            </div>
            <button
              onClick={() => {
                setShowGenDialog(false);
                setGeneratedKey(null);
              }}
              className={`${btnCls} bg-red-600 hover:bg-red-700 mt-2`}
            >
              Done
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
