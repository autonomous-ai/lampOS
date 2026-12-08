# lm ros2 with ROS 2 Jazzy, for a computer without ROS. From lampOS/dev:
#   docker build -f ros2/Dockerfile -t lamp-ros2 .
FROM ros:jazzy-ros-base
RUN apt-get update && apt-get install -y --no-install-recommends python3-pip && rm -rf /var/lib/apt/lists/*
COPY ros2/lamp_ros_msgs /src/lamp_ros_msgs
RUN . /opt/ros/jazzy/setup.sh && colcon build --base-paths /src/lamp_ros_msgs --build-base /tmp/build \
    --install-base /opt/lamp_ros --merge-install && rm -rf /tmp/build log
# The wheel takes Mirror's pages from beside the library (setup.py).
COPY python /src/python
COPY mirror/dist /src/mirror/dist
RUN pip install --no-cache-dir --break-system-packages /src/python
# ros2 in `docker exec` and `docker run` shells alike finds the lamp's service type.
RUN echo '. /opt/ros/jazzy/setup.bash; . /opt/lamp_ros/setup.bash' >> /etc/bash.bashrc \
    && sed -i 's|^source "/opt/ros/$ROS_DISTRO/setup.bash".*|&\nsource /opt/lamp_ros/setup.bash|' /ros_entrypoint.sh
# And in login shells (`docker exec lamp-ros bash -lc ...`, as scripts do).
RUN printf '. /opt/ros/jazzy/setup.sh\n. /opt/lamp_ros/setup.sh\n' > /etc/profile.d/lamp-ros.sh
