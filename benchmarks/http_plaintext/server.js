const http = require("http");
const port = parseInt(process.argv[2] || "18080", 10);
const server = http.createServer((req, res) => {
  if (req.url === "/plaintext") {
    res.writeHead(200, { "Content-Type": "text/plain", "Content-Length": 13 });
    res.end("Hello, World!");
    return;
  }
  res.writeHead(404);
  res.end();
});
server.listen(port, "127.0.0.1");
