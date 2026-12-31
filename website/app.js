const motionPreference = window.matchMedia("(prefers-reduced-motion: reduce)");
const reduceMotion = motionPreference.matches;

const toggle = document.querySelector(".nav-toggle");
const nav = document.querySelector("#site-nav");

if (toggle && nav) {
  toggle.addEventListener("click", () => {
    const open = toggle.getAttribute("aria-expanded") === "true";
    toggle.setAttribute("aria-expanded", String(!open));
    nav.classList.toggle("is-open", !open);
  });

  nav.querySelectorAll("a").forEach((link) => {
    link.addEventListener("click", () => {
      toggle.setAttribute("aria-expanded", "false");
      nav.classList.remove("is-open");
    });
  });
}

const reveals = document.querySelectorAll(".reveal");
if (reduceMotion || !("IntersectionObserver" in window)) {
  reveals.forEach((node) => node.classList.add("is-visible"));
} else {
  const observer = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-visible");
          observer.unobserve(entry.target);
        }
      });
    },
    { threshold: 0.16, rootMargin: "0px 0px -8% 0px" }
  );
  reveals.forEach((node) => observer.observe(node));
}

const heroArt = document.querySelector(".hero-art");
const backWords = [...document.querySelectorAll('[data-halo-ring="back"] span')];
const frontWords = [...document.querySelectorAll('[data-halo-ring="front"] span')];
const haloScene = document.querySelector(".halo-scene");
let haloRadiusX = 0;
let haloRadiusY = 0;

function measureHalo() {
  if (!haloScene) return;
  const ry = Number.parseFloat(getComputedStyle(haloScene).getPropertyValue("--halo-ry"));
  haloRadiusX = haloScene.clientWidth * 0.44;
  haloRadiusY = haloScene.clientHeight * (Number.isFinite(ry) ? ry : 0.34);
}

function placeHalo(angle) {
  if (!backWords.length || !haloRadiusX) return;
  const count = backWords.length;
  for (let i = 0; i < count; i += 1) {
    const a = angle + (i * Math.PI * 2) / count;
    const x = Math.sin(a) * haloRadiusX;
    const z = Math.cos(a);
    const y = z * haloRadiusY;
    const scale = 0.8 + (z + 1) * 0.14;
    const opacity = 0.42 + (z + 1) * 0.28;
    const transform = `translate(-50%, -50%) translate3d(${x.toFixed(2)}px, ${y.toFixed(2)}px, 0) scale(${scale.toFixed(3)})`;
    const front = z >= 0;
    backWords[i].style.transform = transform;
    frontWords[i].style.transform = transform;
    backWords[i].style.opacity = front ? "0" : String(opacity.toFixed(3));
    frontWords[i].style.opacity = front ? String(Math.min(1, opacity + 0.1).toFixed(3)) : "0";
  }
}

if (backWords.length && frontWords.length && haloScene) {
  const syncHalo = (angle) => {
    measureHalo();
    placeHalo(angle);
  };
  syncHalo(reduceMotion ? 0.55 : 0.35);
  window.addEventListener("load", () => {
    measureHalo();
    if (reduceMotion) placeHalo(0.55);
  });
  if (!reduceMotion) {
    let angle = 0.35;
    let last = performance.now();
    let raf = 0;
    let running = false;

    const tick = (now) => {
      const dt = Math.min(48, now - last);
      last = now;
      angle += dt * 0.00042;
      placeHalo(angle);
      raf = window.requestAnimationFrame(tick);
    };

    const startHalo = () => {
      if (running || motionPreference.matches) return;
      running = true;
      measureHalo();
      last = performance.now();
      raf = window.requestAnimationFrame(tick);
    };

    const stopHalo = () => {
      running = false;
      window.cancelAnimationFrame(raf);
    };

    if ("IntersectionObserver" in window && heroArt) {
      const haloObserver = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (entry.isIntersecting) startHalo();
            else stopHalo();
          });
        },
        { threshold: 0.08 }
      );
      haloObserver.observe(heroArt);
    } else {
      startHalo();
    }

    motionPreference.addEventListener("change", () => {
      if (motionPreference.matches) stopHalo();
      else if (heroArt.getBoundingClientRect().bottom > 0) startHalo();
    });
    window.addEventListener("resize", () => syncHalo(angle));
  }
}

function triggerGlitch(withHero) {
  if (motionPreference.matches) return;
  const headings = [...document.querySelectorAll(".glitch")];
  const heading = headings[Math.floor(Math.random() * headings.length)];
  if (heading) {
    heading.classList.add("is-glitching", "is-rgb");
    window.setTimeout(() => heading.classList.remove("is-glitching", "is-rgb"), 180);
  }
  if (withHero && heroArt) {
    heroArt.classList.add("is-vhs", "is-rgb");
    window.setTimeout(() => heroArt.classList.remove("is-vhs", "is-rgb"), 200);
  }
}

if (!reduceMotion) {
  const layers = [...document.querySelectorAll("[data-parallax] img")];
  let ticking = false;

  const updateParallax = () => {
    const midpoint = window.innerHeight / 2;
    layers.forEach((img) => {
      const rect = img.getBoundingClientRect();
      const offset = (rect.top + rect.height / 2 - midpoint) * -0.04;
      img.style.setProperty("--parallax", `${offset.toFixed(2)}px`);
    });
    ticking = false;
  };

  const onScroll = () => {
    if (!ticking) {
      window.requestAnimationFrame(updateParallax);
      ticking = true;
    }
  };

  updateParallax();
  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", onScroll);

  const pulseGlitch = () => {
    triggerGlitch(true);
    const wait = 12000 + Math.random() * 8000;
    window.setTimeout(pulseGlitch, wait);
  };
  window.setTimeout(pulseGlitch, 3600);

  document.querySelectorAll(".hero-art, .glitch").forEach((node) => {
    node.addEventListener("pointerenter", () => triggerGlitch(node === heroArt || node.closest(".hero")));
  });
}

const starCounts = document.querySelectorAll("[data-star-count]");
if (starCounts.length) {
  fetch("https://api.github.com/repos/Maftuuh1922/Agentfone", {
    headers: { Accept: "application/vnd.github+json" },
  })
    .then((response) => (response.ok ? response.json() : Promise.reject()))
    .then((data) => {
      const count = data && data.stargazers_count;
      if (typeof count !== "number" || !Number.isFinite(count) || count < 0) return;
      const label = new Intl.NumberFormat("en").format(count);
      starCounts.forEach((node) => {
        node.hidden = false;
        node.textContent = label;
      });
    })
    .catch(() => {});
}

document.querySelectorAll(".copy").forEach((button) => {
  button.addEventListener("click", async () => {
    const target = document.getElementById(button.dataset.copy);
    if (!target) return;
    try {
      await navigator.clipboard.writeText(target.innerText);
      button.textContent = "Copied";
      window.setTimeout(() => {
        button.textContent = "Copy";
      }, 1600);
    } catch {
      button.textContent = "Select the command";
    }
  });
});
