# Plan

The **Plan** view edits three lists: **Mission**, **Fence** and **Rally points**. You can plan without a vehicle and save to a file.

![A mission on the map, its items on the left, the selected waypoint on the right](images/plan.webp)

## Mission

1. Click the map to add waypoints. Home is added first. Drag a marker to move it.
2. Start with a **Takeoff** and end with **Return to launch** or **Land**. **Insert a command…** adds Takeoff and Return to launch, and also delays, speed changes, servo outputs, jumps and more. For **Land**, add a waypoint on the map and change its **Command** to Land.
3. Select an item to set its altitude and other values. Look at what the altitude is measured from: **above home**, **above sea level** or **above terrain**.
4. Check distance and time at the bottom of the left panel, and that no leg runs through a hill, a building or a fence.
5. Press **Write**. The app reads the list back and compares it with what it sent.

**Survey an area** fills an outlined area with parallel lines. Set the line spacing and direction, then **Add waypoints**.

To fly the mission, go to **Live**, arm the vehicle and hold **Start mission**. It isn't among the buttons at first: add it with the slider icon at the top of **Actions**. A multicopter's mission must begin with a **Takeoff**.

Switching to **AUTO** flies the mission as well, but whether a multicopter then leaves the ground depends on its parameter `AUTO_OPTIONS`.

> If the vehicle is in AUTO while you write, it follows the new mission **at once**. The app asks before it writes to an armed vehicle.
>
> An **empty** mission is different: a vehicle refuses to clear a mission it is flying. Switch to another mode first.

## Fence

Draw **keep-in** and **keep-out** polygons and circles with the tools on the right, then press **Write**. The fence only works when it is switched on in the vehicle: see `FENCE_ENABLE`, `FENCE_TYPE` and `FENCE_ACTION` in **Parameters**.

## Rally points

Places where the vehicle can go on RTL instead of home. Click the map to add them, then **Write**.

## Read, write and files

- **Read** gets the list from the vehicle and replaces the one in the editor.
- The line under the buttons on the left says whether the plan is the **same as on the vehicle** or has **changed**. A changed plan isn't on the vehicle until you write it.
- **Open a file** reads `.waypoints` and `.plan` files, also from Mission Planner and QGroundControl. **Save to a file** writes both kinds; a `.plan` file holds all three lists.
