import express from "express";
const app = express();
app.use(express.json());

app.post("/connect", (req, res) => {
    console.log(req.body);
    res.send("Hello World!");
});

app.listen(6767, () => {
    console.log(`Server listening...`);
});
