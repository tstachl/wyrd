import "./../app.css";
import { mount } from "svelte";
import ShotsApp from "./ShotsApp.svelte";

mount(ShotsApp, { target: document.getElementById("app")! });
