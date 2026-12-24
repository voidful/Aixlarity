import unittest

from toolbox.casing import camel, kebab, pascal, snake, words


class Casing(unittest.TestCase):
    def test_words(self):
        for text, result in [
            ("parseHTTPResponse2Text", ["parse", "http", "response2", "text"]), ("snake_case", ["snake", "case"]),
            ("--a  b--", ["a", "b"]), ("HTTP", ["http"]), ("HTTPServer", ["http", "server"]), ("x1Y2", ["x1", "y2"]),
            ("", []), ("!?", []), ("ABc", ["a", "bc"]), ("version2beta", ["version2beta"]), ("don't", ["don", "t"]),
        ]:
            self.assertEqual(words(text), result, text)

    def test_styles(self):
        text = "Total HTTP requests"
        self.assertEqual(snake(text), "total_http_requests")
        self.assertEqual(kebab(text), "total-http-requests")
        self.assertEqual(pascal(text), "TotalHttpRequests")
        self.assertEqual(camel(text), "totalHttpRequests")
        self.assertEqual([style("--") for style in (snake, kebab, pascal, camel)], [""] * 4)

    def test_there_and_back(self):
        for style in (snake, kebab, pascal, camel):
            self.assertEqual(words(style("read all files")), ["read", "all", "files"])
