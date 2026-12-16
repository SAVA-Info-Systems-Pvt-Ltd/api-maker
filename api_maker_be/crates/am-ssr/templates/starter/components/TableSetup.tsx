import { CONTACTS, CONTACTS_NAME, type Refusal } from '@/lib/contacts';

/** What the server said when the table of the contacts was not reached, and how to reach it. */
export default function TableSetup({ refused }: { refused: Refusal }) {
    return (
        <div class="callout" role="alert">
            <strong>
                The server said {refused.status} : {refused.message}
            </strong>
            <p>To read and write the contacts :</p>
            <ol>
                <li>
                    Make the table <code>{CONTACTS.table}</code> in the database <code>{CONTACTS.database}</code> of the instance{' '}
                    <code>{CONTACTS.instance}</code>, with the columns <code>name</code>, <code>email</code>, <code>company</code>,{' '}
                    <code>city</code>, <code>createdBy</code> and <code>createdAt</code>.
                </li>
                <li>
                    Another instance, database or table : change <code>CONTACTS</code> in <code>lib/contacts.ts</code>, and{' '}
                    <code>{CONTACTS_NAME}</code> in <code>data</code> of <code>site.config.ts</code>.
                </li>
            </ol>
        </div>
    );
}
