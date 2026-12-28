const http = require("http");
const port = parseInt(process.argv[2] || "18090", 10);
const server = http.createServer((req, res) => {
  if (req.url === "/echo" && req.method === "POST") {
    let body = "";
    req.on("data", (chunk) => { body += chunk; });
    req.on("end", () => {
      try {
        const doc = JSON.parse(body);
        const out = JSON.stringify(doc);
        res.writeHead(200, { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(out) });
        res.end(out);
      } catch {
        const err = '{"error":"invalid JSON"}';
        res.writeHead(400, { "Content-Type": "application/json", "Content-Length": Buffer.byteLength(err) });
        res.end(err);
      }
    });
    return;
  }
  res.writeHead(404);
  res.end();
});
server.listen(port, "127.0.0.1");
