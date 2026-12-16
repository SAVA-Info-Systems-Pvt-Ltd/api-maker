"""Smoke test with supabase-py against a running engine of the sample project (TeamBoard) : a select, an insert, a
sign-in, an upload, a function, a realtime broadcast. Skipped unless the engine is named :

    API_MAKER_SMOKE_URL=http://127.0.0.1:54321 API_MAKER_SMOKE_SECRET_KEY=sb_secret_… \
    API_MAKER_SMOKE_PUBLISHABLE_KEY=sb_publishable_… python -m unittest tests.test_smoke
"""

import asyncio
import os
import unittest
import uuid

from api_maker_client import acreate_client, create_client

URL = os.environ.get("API_MAKER_SMOKE_URL")
SECRET = os.environ.get("API_MAKER_SMOKE_SECRET_KEY")
PUBLISHABLE = os.environ.get("API_MAKER_SMOKE_PUBLISHABLE_KEY")
REMOTE = {"engine": "remote"}


@unittest.skipUnless(URL and SECRET and PUBLISHABLE, "no engine named (API_MAKER_SMOKE_URL…)")
class Smoke(unittest.TestCase):
    def setUp(self):
        self.admin = create_client(URL, SECRET, api_maker=REMOTE)
        self.tag = uuid.uuid4().hex[:8]

    def test_select_and_insert(self):
        teams = self.admin.table("teams").select("name").order("name").execute()
        self.assertIsInstance(teams.data, list)
        made = self.admin.table("activity").insert({"kind": f"smoke-{self.tag}", "details": {"from": "python"}}).execute()
        self.assertEqual(made.data[0]["kind"], f"smoke-{self.tag}")
        self.admin.table("activity").delete().eq("kind", f"smoke-{self.tag}").execute()
        gone = self.admin.table("activity").select("id", count="exact").eq("kind", f"smoke-{self.tag}").execute()
        self.assertEqual(gone.count, 0)

    def test_sign_in(self):
        email = f"smoke-{self.tag}@example.com"
        made = self.admin.auth.admin.create_user({"email": email, "password": "smoke-password-1", "email_confirm": True})
        try:
            user = create_client(URL, PUBLISHABLE, api_maker=REMOTE)
            session = user.auth.sign_in_with_password({"email": email, "password": "smoke-password-1"})
            self.assertEqual(session.user.email, email)
            self.assertTrue(session.session.access_token.count(".") == 2)
            self.assertEqual(user.auth.get_user().user.id, made.user.id)
        finally:
            self.admin.auth.admin.delete_user(made.user.id)

    def test_upload_and_download(self):
        path = f"smoke/{self.tag}.txt"
        bucket = self.admin.storage.from_("attachments")
        bucket.upload(path, b"from python", {"content-type": "text/plain"})
        try:
            self.assertEqual(bucket.download(path), b"from python")
            self.assertTrue(bucket.get_public_url(path).endswith(f"/storage/v1/object/public/attachments/{path}"))
        finally:
            bucket.remove([path])

    def test_function(self):
        answer = create_client(URL, PUBLISHABLE, api_maker=REMOTE).functions.invoke("hello", {"body": {"name": "Python"}})
        self.assertIn(b'"Hello Python!"', answer if isinstance(answer, bytes) else str(answer).encode())

    def test_realtime_broadcast(self):
        async def run():
            client = await acreate_client(URL, PUBLISHABLE, api_maker=REMOTE)
            heard = asyncio.get_running_loop().create_future()
            channel = client.channel(f"room:smoke-{self.tag}", {"config": {"broadcast": {"self": True}}})
            channel.on_broadcast("ping", lambda payload: heard.done() or heard.set_result(payload))
            joined = asyncio.get_running_loop().create_future()
            await channel.subscribe(lambda status, error=None: status == "SUBSCRIBED" and not joined.done() and joined.set_result(True))
            await asyncio.wait_for(joined, 10)
            await channel.send_broadcast("ping", {"from": "python"})
            payload = await asyncio.wait_for(heard, 10)
            await client.remove_channel(channel)
            return payload

        payload = asyncio.run(run())
        self.assertEqual(payload["payload"], {"from": "python"})


if __name__ == "__main__":
    unittest.main()
