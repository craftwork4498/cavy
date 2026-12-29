#import "../cv.typ"

// One #cv.employer per company, newest first.
// Leave out `until` for your current role and it shows as "Present".

// Several roles at one company are grouped under a single heading.
#cv.employer("Northwind Example Systems Ltd",
  cv.role("Senior Software Engineer", cv.date(2024, 4))[
    - Lead a team of five building a Rust event-processing platform handling 40,000 messages per second.
    - Cut infrastructure costs by 35% by replacing a polling design with a streaming one.
    - Introduced design reviews and written decision records, now used by four other teams.
    - Mentor two junior engineers and run the technical stage of hiring interviews.
  ],
  cv.role("Software Engineer", cv.date(2022, 1), until: cv.date(2024, 4))[
    - Built and operated Go microservices on Kubernetes, serving 200 business customers.
    - Reduced the median CI pipeline time from 24 to 7 minutes through caching and test splitting.
    - Led the migration from a single PostgreSQL instance to a replicated cluster with no customer downtime.
  ],
)

// A single role goes on one line with the company name.
#cv.employer("University of Exampleton",
  cv.role("Research Software Engineer", cv.date(2019, 10), until: cv.date(2021, 12))[
    - Developed an open-source simulator for consensus protocols in C++ and Python, used in three published papers.
    - Designed and ran reproducible experiments across a 64-node cluster using Slurm and Apptainer.
    - Taught a two-day course on testing and version control to 30 PhD students.
  ],
)

#cv.employer("Placeholder Analytics",
  cv.role("Software Engineering Intern", cv.date(2018, 6), until: cv.date(2018, 9))[
    - Built an internal dashboard in TypeScript and React to monitor data quality.
    - Added property-based tests to a Python data pipeline, uncovering two long-standing bugs.
  ],
)
