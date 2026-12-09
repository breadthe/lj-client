import type { Component } from "svelte";
import BriefcaseIcon from "@lucide/svelte/icons/briefcase";
import KanbanIcon from "@lucide/svelte/icons/kanban";
import ListFilterIcon from "@lucide/svelte/icons/list-filter";
import SettingsIcon from "@lucide/svelte/icons/settings";

export type NavItem = {
  label: string;
  href: "/" | "/pipeline" | "/profiles" | "/settings";
  icon: Component;
};

/** Main sections, top of the sidebar. */
export const mainNav: NavItem[] = [
  { label: "Jobs", href: "/", icon: BriefcaseIcon },
  { label: "Pipeline", href: "/pipeline", icon: KanbanIcon },
  { label: "Search profiles", href: "/profiles", icon: ListFilterIcon },
];

/** Pinned to the bottom of the sidebar. */
export const footerNav: NavItem[] = [{ label: "Settings", href: "/settings", icon: SettingsIcon }];

/** A section is active on its own path and any sub-path ("/" only matches exactly). */
export function isActive(href: NavItem["href"], pathname: string): boolean {
  return href === "/" ? pathname === "/" : pathname === href || pathname.startsWith(href + "/");
}
