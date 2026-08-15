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

interface SshKeyInfo {
  filename: string;
  private_path: string;
  public_path: string | null;
  public_key_content: string | null;
  key_type: string | null;
  comment: string | null;
  used_by: number;
}

interface ConfirmRequest {
  title: string;
  message: string;
  confirmLabel: string;
  action: () => void;
}

const DEFAULT_INPUT: AccountInput = {
  label: "",
  name: "",
  email: "",
  provider: "github",
  ssh_key_path: null,
  https_token: null,
  https_username: null,
  use_ssh: true,
};

const inputCls = "w-full px-2.5 py-1.5 bg-zinc-700 rounded border border-zinc-600 text-sm";
const btnCls = "px-2.5 py-1.5 rounded text-xs font-medium transition disabled:opacity-50";
const btnSm = "px-2 py-1 rounded text-xs transition disabled:opacity-50";

// Mirror of the backend slug rule in ssh.rs: lowercase, non-alphanumerics -> '_'.
const slugify = (s: string) => s.toLowerCase().replace(/[^a-z0-9]/g, "_");

const APP_VERSION = "0.2.0";
const APP_AUTHOR = "Dương Trường Vũ";
const APP_EMAIL = "yang.changvu@gmail.com";

interface ChangelogEntry {
  ver: string;
  date: string;
  desc: string;
}

const CHANGELOG: ChangelogEntry[] = [
  {
    ver: "0.2.0",
    date: "2026-08-15",
    desc: "SSH key management: on-machine key panel, rename/delete keys, auto-generate key on save, merged Add+Generate, custom confirm & about dialogs.",
  },
  {
    ver: "0.1.0",
    date: "2026-08-14",
    desc: "MVP: switch Git identity (SSH/HTTPS) per account, system tray quick-switch, SSH key generation, connection test.",
  },
];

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
  const [generatedKeyPath, setGeneratedKeyPath] = useState<string | null>(null);
  const [showGenDialog, setShowGenDialog] = useState(false);
  // "generated" right after creating a key, "view" when opening an existing one.
  const [keyDialogMode, setKeyDialogMode] = useState<"generated" | "view">("generated");
  const [showAbout, setShowAbout] = useState(false);
  const [currentIdentity, setCurrentIdentity] = useState<CurrentIdentity | null>(null);
  const [sshKeys, setSshKeys] = useState<SshKeyInfo[]>([]);
  const [renamingKeyPath, setRenamingKeyPath] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  // True once the user has manually edited the SSH path field; while false the
  // path auto-follows the label so it previews the file Generate will create.
  const [pathTouched, setPathTouched] = useState(false);
  const [confirmState, setConfirmState] = useState<ConfirmRequest | null>(null);

  const showToast = (msg: string) => {
    setToast(msg);
    setTimeout(() => setToast(null), 3000);
  };

  const load = useCallback(async () => {
    try {
      const list = await invoke<Account[]>("list_accounts");
      const active = await invoke<Account | null>("get_active_account");
      const identity = await invoke<CurrentIdentity>("detect_current_git_identity");
      const keys = await invoke<SshKeyInfo[]>("list_ssh_keys");
      setAccounts(list);
      setActiveId(active?.id ?? null);
      setCurrentIdentity(identity);
      setSshKeys(keys);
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
    setPathTouched(false);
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
    // Editing an existing account: its path is a real key, don't auto-follow the label.
    setPathTouched(true);
  };

  const requestConfirm = (req: ConfirmRequest) => setConfirmState(req);

  const handleSave = async () => {
    setLoading(true);
    setError(null);
    try {
      let input: AccountInput = { ...form };
      let generatedPub: string | null = null;

      if (input.use_ssh) {
        // Derive the path from the label if it was never filled/touched.
        if (!input.ssh_key_path) {
          const slug = slugify(input.label);
          input.ssh_key_path = slug ? `~/.ssh/id_ed25519_${slug}` : null;
        }
        if (!input.ssh_key_path) {
          throw new Error("SSH key path is required (enter a label or a path)");
        }
        if (!input.label.trim() || !input.email.trim()) {
          throw new Error("Label and Email are required to generate the SSH key");
        }
        // If the key file doesn't exist yet, generate it as part of saving.
        const exists = await invoke<boolean>("ssh_key_exists", {
          path: input.ssh_key_path,
        });
        if (!exists) {
          const result = await invoke<{
            private_key_path: string;
            public_key_content: string;
          }>("generate_ssh_key", {
            label: input.label,
            email: input.email,
            keyType: null,
          });
          input.ssh_key_path = result.private_key_path;
          generatedPub = result.public_key_content;
          setGeneratedKeyPath(result.private_key_path);
        }
      }

      if (editId) {
        await invoke("update_account", { id: editId, input });
      } else {
        await invoke("add_account", { input });
      }
      setShowForm(false);
      await load();
      showToast(editId ? "Account updated" : "Account added");
      if (generatedPub) {
        setGeneratedKey(generatedPub);
        setKeyDialogMode("generated");
        setShowGenDialog(true);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleDelete = (acc: Account) => {
    let msg = `This removes the account "${acc.label}" from gitVu.`;
    if (acc.use_ssh && acc.ssh_key_path) {
      const accFile = acc.ssh_key_path.split(/[\/\\]/).pop();
      const linkedKey = sshKeys.find((k) => k.filename === accFile);
      if (linkedKey && linkedKey.used_by <= 1) {
        msg += `\n\nThe SSH key "${linkedKey.filename}" will also be deleted from this machine.`;
      }
    }
    requestConfirm({
      title: "Delete account",
      message: msg,
      confirmLabel: "Delete account",
      action: async () => {
        setConfirmState(null);
        setLoading(true);
        try {
          await invoke("delete_account", { id: acc.id });
          await load();
          showToast("Account deleted");
        } catch (e) {
          setError(String(e));
        } finally {
          setLoading(false);
        }
      },
    });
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

  const handleViewPublicKey = async (account: Account) => {
    if (!account.ssh_key_path) return;
    setLoading(true);
    setError(null);
    try {
      const pubKey = await invoke<string>("read_account_public_key", {
        sshKeyPath: account.ssh_key_path,
      });
      setGeneratedKey(pubKey.trim());
      setGeneratedKeyPath(account.ssh_key_path);
      setKeyDialogMode("view");
      setShowGenDialog(true);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const handleCopyKeyPublic = (key: SshKeyInfo) => {
    if (!key.public_key_content) {
      setError(`No public key for ${key.filename}`);
      return;
    }
    copyToClipboard(key.public_key_content.trim());
  };

  const handleDeleteKey = (key: SshKeyInfo) => {
    let msg = `This permanently deletes the key "${key.filename}" from this machine.`;
    if (key.used_by > 0) {
      msg += `\n\n${key.used_by} account(s) reference this key and will lose their key binding.`;
    }
    requestConfirm({
      title: "Delete SSH key",
      message: msg,
      confirmLabel: "Delete key",
      action: async () => {
        setConfirmState(null);
        setLoading(true);
        try {
          await invoke("delete_ssh_key", { path: key.private_path });
          await load();
          showToast("SSH key deleted");
        } catch (e) {
          setError(String(e));
        } finally {
          setLoading(false);
        }
      },
    });
  };

  const startRename = (key: SshKeyInfo) => {
    setRenamingKeyPath(key.private_path);
    // Pre-fill with a label derived from the current filename (strip "id_ed25519_" prefix).
    const stripped = key.filename.replace(/^id_[a-z0-9]+_/, "");
    setRenameValue(stripped || key.filename);
  };

  const commitRename = async () => {
    if (!renamingKeyPath) return;
    const label = renameValue.trim();
    if (!label) {
      setError("Label cannot be empty");
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const result = await invoke<{ new_path: string; accounts_updated: number }>(
        "rename_ssh_key",
        { path: renamingKeyPath, newLabel: label }
      );
      setRenamingKeyPath(null);
      setRenameValue("");
      await load();
      showToast(
        result.accounts_updated > 0
          ? `Renamed · ${result.accounts_updated} account(s) updated`
          : "SSH key renamed"
      );
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  const cancelRename = () => {
    setRenamingKeyPath(null);
    setRenameValue("");
  };

  // Keys not linked to any account are the "on-machine" keys worth surfacing;
  // keys tied to accounts already appear in the account rows above.
  const unmanagedKeys = sshKeys.filter((k) => k.used_by === 0);
  const activeKeyFile =
    currentIdentity?.ssh_identity?.split(/[\/\\]/).pop() ?? null;

  // Frontend validation mirroring the backend rules so the save button only
  // enables when the form is complete.
  const emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.email.trim());
  const formValid =
    form.label.trim() !== "" &&
    form.name.trim() !== "" &&
    form.email.trim() !== "" &&
    emailOk &&
    (form.use_ssh
      ? (form.ssh_key_path ?? "").trim() !== ""
      : (form.https_username ?? "").trim() !== "" &&
        (editId ? true : (form.https_token ?? "").trim() !== ""));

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
          <div className="flex items-center gap-2">
            <button
              onClick={() => setShowAbout(true)}
              className={`${btnCls} bg-zinc-700 hover:bg-zinc-600`}
              title="About gitVu"
            >
              About
            </button>
            <button
              onClick={openAdd}
              disabled={loading}
              className={`${btnCls} bg-red-600 hover:bg-red-700`}
            >
              + Add
            </button>
          </div>
        </header>

        {error && !showForm && (
          <div className="mb-2 p-2 bg-red-900/50 border border-red-700 rounded text-xs text-red-200 shrink-0">
            {error}
          </div>
        )}

        {showForm && (
          <div
            className="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4"
            onClick={() => setShowForm(false)}
          >
            <div
              className="bg-zinc-800 rounded-lg border border-zinc-600 p-4 max-w-lg w-full"
              onClick={(e) => e.stopPropagation()}
            >
              <h3 className="text-base font-semibold mb-2 text-red-400">
                {editId ? "Edit account" : "Add account"}
              </h3>
              <div className="grid grid-cols-2 gap-2">
            <input
              className={inputCls}
              placeholder="Label * (Work, Personal)"
              value={form.label}
              onChange={(e) => {
                const label = e.target.value;
                const next = { ...form, label };
                if (!pathTouched && form.use_ssh) {
                  const slug = slugify(label);
                  next.ssh_key_path = slug ? `~/.ssh/id_ed25519_${slug}` : null;
                }
                setForm(next);
              }}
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
              placeholder="Git user.name *"
              value={form.name}
              onChange={(e) => setForm({ ...form, name: e.target.value })}
            />
            <input
              className={inputCls}
              placeholder="Git user.email *"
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
              <div className="col-span-2">
                <input
                  className={`${inputCls} w-full`}
                  placeholder="SSH key path (auto-fills from label)"
                  value={form.ssh_key_path ?? ""}
                  onChange={(e) => {
                    setPathTouched(true);
                    setForm({ ...form, ssh_key_path: e.target.value || null });
                  }}
                />
                <p className="text-[10px] text-zinc-500 mt-1">
                  If this key doesn't exist yet, it will be generated automatically when you save.
                </p>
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
            {error && (
              <div className="col-span-2 text-xs text-red-300 bg-red-900/40 border border-red-700 rounded p-2">
                {error}
              </div>
            )}
            <div className="flex gap-2 col-span-2">
              <button
                onClick={handleSave}
                disabled={loading || !formValid}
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
                      ? "bg-emerald-950/40 border-emerald-700"
                      : "bg-zinc-800 border-zinc-700 hover:border-zinc-600"
                  }`}
                >
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-sm">{acc.label}</span>
                      {acc.id === activeId && (
                        <span className="px-1.5 py-0.5 bg-emerald-600 text-[10px] rounded">active</span>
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
                          onClick={() => handleViewPublicKey(acc)}
                          disabled={loading}
                          className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                          title="View public key"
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
                      onClick={() => handleDelete(acc)}
                      className={`${btnSm} bg-zinc-700 hover:bg-red-800`}
                    >
                      Del
                    </button>
                  </div>
                </div>
              ))}
            </div>
          )}

          {/* On-machine SSH keys */}
          <div className="mt-3 pt-2 border-t border-zinc-800">
            <div className="flex items-center justify-between mb-1.5">
              <h2 className="text-[11px] uppercase tracking-wide text-zinc-500 font-semibold">
                Other SSH keys in ~/.ssh
                {unmanagedKeys.length > 0 && (
                  <span className="ml-1 text-zinc-400">({unmanagedKeys.length})</span>
                )}
              </h2>
              <button
                onClick={async () => {
                  try {
                    await invoke("open_ssh_dir");
                  } catch (e) {
                    setError(String(e));
                  }
                }}
                className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                title="Open ~/.ssh folder"
              >
                Open folder
              </button>
            </div>

            {unmanagedKeys.length === 0 ? (
              <p className="text-xs text-zinc-600 py-2">
                All SSH keys on this machine are linked to the accounts above.
              </p>
            ) : (
              <div className="space-y-1.5">
                {unmanagedKeys.map((key) =>
                  renamingKeyPath === key.private_path ? (
                    <div
                      key={key.private_path}
                      className="p-2.5 rounded-lg border border-zinc-700 bg-zinc-800 flex items-center gap-2"
                    >
                      <input
                        autoFocus
                        className={`${inputCls} flex-1`}
                        placeholder="New label"
                        value={renameValue}
                        onChange={(e) => setRenameValue(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") commitRename();
                          if (e.key === "Escape") cancelRename();
                        }}
                      />
                      <button
                        onClick={commitRename}
                        disabled={loading || !renameValue.trim()}
                        className={`${btnSm} bg-emerald-700 hover:bg-emerald-600`}
                      >
                        Save
                      </button>
                      <button
                        onClick={cancelRename}
                        className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                      >
                        Cancel
                      </button>
                    </div>
                  ) : (
                    <div
                      key={key.private_path}
                      className={`p-2.5 rounded-lg border flex items-center justify-between ${
                        activeKeyFile === key.filename
                          ? "bg-emerald-950/40 border-emerald-700"
                          : "bg-zinc-800 border-zinc-700"
                      }`}
                    >
                      <div className="flex-1 min-w-0">
                        <div className="flex items-center gap-2 flex-wrap">
                          <span className="font-mono text-xs">{key.filename}</span>
                          {activeKeyFile === key.filename && (
                            <span className="px-1.5 py-0.5 bg-emerald-600 text-[10px] rounded">
                              active
                            </span>
                          )}
                          {key.key_type && (
                            <span className="px-1.5 py-0.5 bg-emerald-900/50 text-emerald-300 text-[10px] rounded">
                              {key.key_type.replace(/^ssh-/, "").replace(/^ecdsa-sha2-.*/, "ecdsa")}
                            </span>
                          )}
                          {!key.public_path && (
                            <span className="text-[10px] text-amber-400">no .pub</span>
                          )}
                        </div>
                        {key.comment && (
                          <div className="text-[11px] text-zinc-500 truncate">{key.comment}</div>
                        )}
                      </div>
                      <div className="flex gap-1 ml-2 shrink-0">
                        {key.public_key_content && (
                          <button
                            onClick={() => handleCopyKeyPublic(key)}
                            className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                            title="Copy public key"
                          >
                            Copy
                          </button>
                        )}
                        <button
                          onClick={() => startRename(key)}
                          disabled={loading}
                          className={`${btnSm} bg-zinc-700 hover:bg-zinc-600`}
                          title="Rename key file"
                        >
                          Rename
                        </button>
                        <button
                          onClick={() => handleDeleteKey(key)}
                          disabled={loading}
                          className={`${btnSm} bg-zinc-700 hover:bg-red-800`}
                          title="Delete key pair"
                        >
                          Del
                        </button>
                      </div>
                    </div>
                  )
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {toast && (
        <div className="fixed bottom-4 right-4 px-3 py-1.5 bg-emerald-900/90 border border-emerald-600 text-emerald-100 rounded text-xs shadow-lg">
          {toast}
        </div>
      )}

      {showGenDialog && generatedKey && (
        <div
          className="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4"
          onClick={() => {
            setShowGenDialog(false);
            setGeneratedKey(null);
            setGeneratedKeyPath(null);
          }}
        >
          <div
            className="bg-zinc-800 rounded-lg border border-zinc-600 p-4 max-w-xl w-full"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 className="text-base font-semibold mb-1 text-emerald-400">
              {keyDialogMode === "generated" ? "SSH Key Generated" : "SSH Public Key"}
            </h3>
            <p className="text-xs text-zinc-400 mb-2">
              Copy to GitHub → Settings → SSH and GPG keys → New SSH key
            </p>
            {generatedKeyPath && (
              <p className="text-[10px] text-zinc-500 font-mono mb-2">
                Saved to {generatedKeyPath}
              </p>
            )}
            <div className="p-2.5 bg-zinc-900 rounded border border-zinc-700 max-h-32 overflow-auto">
              <code className="text-[10px] font-mono break-all leading-relaxed text-zinc-200">
                {generatedKey}
              </code>
            </div>
            <div className="flex gap-2 justify-end mt-3">
              <button
                onClick={() => copyToClipboard(generatedKey)}
                className={`${btnCls} bg-emerald-700 hover:bg-emerald-600`}
              >
                Copy public key
              </button>
              <button
                onClick={() => {
                  setShowGenDialog(false);
                  setGeneratedKey(null);
                  setGeneratedKeyPath(null);
                }}
                className={`${btnCls} bg-zinc-700 hover:bg-zinc-600`}
              >
                Done
              </button>
            </div>
          </div>
        </div>
      )}

      {confirmState && (
        <div
          className="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4"
          onClick={() => setConfirmState(null)}
        >
          <div
            className="bg-zinc-800 rounded-lg border border-zinc-600 p-4 max-w-md w-full"
            onClick={(e) => e.stopPropagation()}
          >
            <h3 className="text-base font-semibold mb-2 text-red-400">
              {confirmState.title}
            </h3>
            <p className="text-sm text-zinc-300 whitespace-pre-line mb-3">
              {confirmState.message}
            </p>
            <div className="flex gap-2 justify-end">
              <button
                onClick={() => setConfirmState(null)}
                className={`${btnCls} bg-zinc-700 hover:bg-zinc-600`}
              >
                Cancel
              </button>
              <button
                onClick={confirmState.action}
                disabled={loading}
                className={`${btnCls} bg-red-600 hover:bg-red-700`}
              >
                {confirmState.confirmLabel}
              </button>
            </div>
          </div>
        </div>
      )}

      {showAbout && (
        <div
          className="fixed inset-0 bg-black/60 flex items-center justify-center z-50 p-4"
          onClick={() => setShowAbout(false)}
        >
          <div
            className="bg-zinc-800 rounded-lg border border-zinc-600 p-4 max-w-lg w-full max-h-[80vh] overflow-y-auto"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="mb-3">
              <div className="flex items-baseline gap-2">
                <span className="text-xl font-bold text-red-400">gitVu</span>
                <span className="px-1.5 py-0.5 bg-zinc-700 text-[10px] rounded text-zinc-300">
                  v{APP_VERSION}
                </span>
              </div>
              <p className="text-xs text-zinc-400 mt-0.5">Git Account Manager</p>
              <div className="text-sm text-zinc-300 mt-2 flex items-center gap-1.5 flex-wrap">
                <span className="font-medium">{APP_AUTHOR}</span>
                <span className="text-zinc-600">·</span>
                <span className="text-zinc-500 text-xs">{APP_EMAIL}</span>
              </div>
            </div>

            <div className="text-[11px] uppercase tracking-wide text-zinc-500 font-semibold mb-1.5">
              Changelog
            </div>
            <div className="space-y-2">
              {CHANGELOG.map((e) => (
                <div key={e.ver} className="border-l-2 border-zinc-700 pl-2.5">
                  <div className="flex items-baseline gap-2">
                    <span className="text-xs font-semibold text-emerald-400">v{e.ver}</span>
                    <span className="text-[10px] text-zinc-500">{e.date}</span>
                  </div>
                  <p className="text-xs text-zinc-400 leading-relaxed">{e.desc}</p>
                </div>
              ))}
            </div>

            <div className="flex justify-end mt-3">
              <button
                onClick={() => setShowAbout(false)}
                className={`${btnCls} bg-zinc-700 hover:bg-zinc-600`}
              >
                Close
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
