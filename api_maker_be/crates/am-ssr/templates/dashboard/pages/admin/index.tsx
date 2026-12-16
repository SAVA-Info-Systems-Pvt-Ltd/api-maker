import type { PageConfig, PageProps } from 'am-ssr';
import team from '@/data/team.json';

export const config: PageConfig = { title: 'Admin' };

export default function Admin({ ctx }: PageProps) {
    return (
        <>
            <h1 class="h3 mb-3">The team</h1>
            <div class="card">
                <div class="table-responsive">
                    <table class="table align-middle mb-0">
                        <thead>
                            <tr>
                                <th>Name</th>
                                <th>Email</th>
                                <th>Role</th>
                                <th>Groups</th>
                            </tr>
                        </thead>
                        <tbody>
                            {team.map((person) => (
                                <tr class={{ 'table-primary': person.email === ctx.user?.email }}>
                                    <td>{person.name}</td>
                                    <td>{person.email}</td>
                                    <td>{person.role}</td>
                                    <td>{person.groups.join(', ')}</td>
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>
            </div>
            <p class="small text-body-secondary mt-3">
                The people and their groups are the rows of the table of the auth provider <code>staff</code> : change them in the
                admin panel, or in the table.
            </p>
        </>
    );
}
