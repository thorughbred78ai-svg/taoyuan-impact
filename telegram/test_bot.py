import os
import unittest
from unittest.mock import patch

os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
import bot


class BotTest(unittest.TestCase):
    def test_whitelist_and_id(self):
        state = {"subscriptions": {}}
        self.assertIn("未授權", bot.handle_text(999, "/help", state))
        self.assertIn("999", bot.handle_text(999, "/id", state))

    def test_format_sample(self):
        self.assertIn("大園區", bot.format_sample())

    def test_push_only_new(self):
        state = {"subscriptions": {"123": {"keyword": "", "seen_ids": ["old"]}}}
        items = [
            {"id": "old", "text": "old item"},
            {"id": "new", "text": "new item"},
        ]
        with patch.object(bot, "fetch_items", return_value=items), \
             patch.object(bot, "save_state"):
            messages = bot.new_push_messages(state)
        self.assertEqual(len(messages), 1)
        self.assertIn("new item", messages[0][1])
        self.assertNotIn("old item", messages[0][1])
        self.assertEqual(state["subscriptions"]["123"]["seen_ids"], ["old", "new"])


if __name__ == "__main__":
    unittest.main()
