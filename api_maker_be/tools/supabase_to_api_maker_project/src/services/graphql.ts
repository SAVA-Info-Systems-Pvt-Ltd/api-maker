// GraphQL : /graphql/v1 (pg_graphql), as an app asks it. The caller's key, and the user's token when someone signed
// in : the policies of the tables decide what each one reads, as through the client.

/** A GraphQL request : the key of the app, and the token of the user (else the key, as supabase-js sends it). */
export function graphql(
    url: string,
    key: string,
    query: string,
    variables?: Record<string, unknown>,
    accessToken?: string,
): Promise<Response> {
    return fetch(`${url}/graphql/v1`, {
        method: 'POST',
        headers: {
            apikey: key,
            Authorization: `Bearer ${accessToken ?? key}`,
            'Content-Type': 'application/json',
        },
        body: JSON.stringify(variables ? { query, variables } : { query }),
    })
}

/** The published posts, for anyone. */
export const PUBLISHED_POSTS = `{
  public_postsCollection(orderBy: [{ id: AscNullsLast }]) { edges { node { title published } } }
}`

/** The tasks a member sees. */
export const MY_TASKS = `{
  tasksCollection(orderBy: [{ id: AscNullsLast }]) { edges { node { title status } } }
}`

/** One task by its title. */
export const TASK_BY_TITLE = `query TaskByTitle($title: String!) {
  tasksCollection(filter: { title: { eq: $title } }) { edges { node { title priority } } }
}`

/** A comment of the signed-in member on a task. */
export const ADD_COMMENT = `mutation AddComment($task: BigInt!, $body: String!) {
  insertIntocommentsCollection(objects: [{ task_id: $task, body: $body }]) { affectedCount records { body } }
}`
