import { mount } from "svelte";
import NotFoundScreen from "./screens/NotFoundScreen.svelte";
import "./app.css";

const target = document.getElementById("app");
if (!target) throw new Error("missing #app element");

export default mount(NotFoundScreen, { target });
