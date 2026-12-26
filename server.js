import express from "express";
const app = express();
app.use(express.json());

let peers = [];
let promise = null;

app.get("/ping", (_, res) => {
    res.send("Pong");
});

app.post("/connect", async (req, res) => {
    const udpIp = req.body.udpIp;

    if (peers.length == 0) {
        peers.push(udpIp);

        res.on("close", () => {
            if (!res.writableFinished) {
                console.log("1 dropped");
                peers = [];
                promise = null;
            }
        });

        console.log("1 waiting...");
        const other = await new Promise(r => { promise = r; });
        console.log("1 sent");
        res.json({ peer: other });

    } else if (peers.length == 1) {
        promise(udpIp);
        console.log("2 sent");
        res.json({ peer: peers[0] });
        peers = [];
        promise = null;
    }
});

app.listen(6767, () => {
    console.log(`Server listening...`);
});
