import { IDeploymentHooks } from '../../../interfaces/shared/models/IDeploymentHooks';

/**
 * What the page CI/CD Integration works out by itself : the address of a deployment hook, how each Git host calls it,
 * who may call it, and the words of a failed answer.
 */

/** The address of a deployment hook : what a pipeline or a Git host calls (`GET|POST /api/sites/deploy/…`). */
export function hookAddress(origin: string, apiPath: string, hookUrl: string, token: string, withSecret: boolean, branch = ''): string {
    let address = `${(origin || '').replace(/\/+$/, '')}/api/sites/deploy/${apiPath}/${hookUrl}?token=${encodeURIComponent(token || '')}`;
    if (branch) address += `&branch=${encodeURIComponent(branch)}`;
    if (withSecret) address += '&secret=YOUR_SECRET_VALUE';
    return address;
}

/** How a Git host calls a hook : where its setting is, and what goes in each of its fields. */
export interface IHostGuide {
    id: string;
    name: string;
    icon: string;
    steps: string[];
}

/** How each Git host is set up to call a hook on a push : the address without the secret, the secret in its own field. */
export function hostGuides(address: string): IHostGuide[] {
    return [
        {
            id: 'github', name: 'GitHub', icon: 'fab fa-github',
            steps: [
                'Repository → Settings → Webhooks → Add webhook.',
                `Payload URL : ${address}`,
                'Content type : application/json. Secret : the secret of this hook.',
                'Which events : Just the push event. Save : GitHub sends a ping, the hook answers it.',
            ],
        },
        {
            id: 'gitlab', name: 'GitLab', icon: 'fab fa-gitlab',
            steps: [
                'Project → Settings → Webhooks → Add new webhook.',
                `URL : ${address}`,
                'Secret token : the secret of this hook. Trigger : Push events (a branch filter is optional).',
            ],
        },
        {
            id: 'bitbucket', name: 'Bitbucket', icon: 'fab fa-bitbucket',
            steps: [
                'Repository settings → Webhooks → Add webhook.',
                `URL : ${address}`,
                'Secret : the secret of this hook. Triggers : Repository push.',
            ],
        },
        {
            id: 'gitea', name: 'Gitea / Forgejo / Gogs', icon: 'fas fa-mug-hot',
            steps: [
                'Repository → Settings → Webhooks → Add webhook → Gitea (or Forgejo, Gogs).',
                `Target URL : ${address}`,
                'HTTP method POST, content type application/json, Secret : the secret of this hook. Trigger on : Push events.',
            ],
        },
        {
            id: 'azure', name: 'Azure DevOps', icon: 'fab fa-microsoft',
            steps: [
                'Project settings → Service hooks → Web Hooks → Code pushed.',
                `URL : ${address}`,
                'Basic authentication : any user name, and the secret of this hook as its password.',
            ],
        },
        {
            id: 'other', name: 'Any other caller', icon: 'fas fa-terminal',
            steps: [
                'A GET or a POST to the address with &secret=YOUR_SECRET_VALUE added, or the header X-AM-Secret.',
                `curl -fsS "${address}&secret=YOUR_SECRET_VALUE"`,
                'A host which signs its body as GitHub does (X-Hub-Signature-256) works too.',
            ],
        },
    ];
}

/** Who may call a hook, in words : its allowed addresses, or anybody who has its token and its secret. */
export function callersText(hook: Pick<IDeploymentHooks, 'allowedIPs'>): string {
    const count = hook?.allowedIPs?.length || 0;
    if (!count) return 'Any address with the secret';
    return `${count} allowed address${count === 1 ? '' : 'es'}`;
}

/** What a failed answer of the server says, else the words given. */
export function errorText(failed: any, fallback: string): string {
    const first = failed?.errors?.[0] ?? failed?.error?.errors?.[0];
    const text = typeof first === 'string' ? first : first?.message;
    return text || (typeof failed?.error?.message === 'string' ? failed.error.message : '') || fallback;
}
