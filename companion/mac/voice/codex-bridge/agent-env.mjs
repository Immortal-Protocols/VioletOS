// What a coding-agent CLI started by the voice bridge inherits: this process's environment without the SSH
// agent socket, API tokens and other credentials, except the sign-in that CLI itself needs. The same rule as
// AgentJail.scrubbed in the Mac app (companion/mac/VioletAgent/AgentJail.swift); docs/agent-security-rfc.md
// Invariant 4.
const NAMES = new Set([
  'SSH_AUTH_SOCK', 'SSH_AGENT_PID', 'GPG_AGENT_INFO', 'GITHUB_TOKEN', 'GH_TOKEN', 'GH_ENTERPRISE_TOKEN',
  'GITHUB_PAT', 'OPENAI_API_KEY', 'ANTHROPIC_API_KEY', 'ANTHROPIC_AUTH_TOKEN', 'GEMINI_API_KEY', 'GOOGLE_API_KEY',
  'GOOGLE_APPLICATION_CREDENTIALS', 'AWS_ACCESS_KEY_ID', 'AWS_SECRET_ACCESS_KEY', 'AWS_SESSION_TOKEN',
  'AWS_PROFILE', 'NPM_TOKEN', 'NODE_AUTH_TOKEN', 'CARGO_REGISTRY_TOKEN', 'HF_TOKEN', 'HUGGING_FACE_HUB_TOKEN',
  'KUBECONFIG', 'DOCKER_AUTH_CONFIG', 'OP_SESSION', 'VAULT_TOKEN', 'AZURE_CLIENT_SECRET',
]);
const SUFFIXES = ['_TOKEN', '_SECRET', '_PASSWORD', '_PASSWD', '_KEY', '_CREDENTIALS', '_COOKIE'];
const PREFIXES = ['CHARIOT_', 'VIOLET_CHARIOT', 'OP_SESSION_', 'AWS_'];

export function isSecret(name) {
  const upper = name.toUpperCase();
  return NAMES.has(upper) || SUFFIXES.some(s => upper.endsWith(s)) || PREFIXES.some(p => upper.startsWith(p));
}

export function agentEnv(keep = [], env = process.env) {
  const out = {};
  for (const [k, v] of Object.entries(env)) if (keep.includes(k) || !isSecret(k)) out[k] = v;
  for (const k of ['SSH_CLIENT', 'SSH_TTY', 'SSH_CONNECTION']) delete out[k];
  return out;
}
